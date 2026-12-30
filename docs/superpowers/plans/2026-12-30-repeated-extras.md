# What Only Repeats Among a Disc's Extras. Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** An extra holds each sound once, and of two extras with the same picture and sound one is filed.

**Architecture:** A new pure module `core::keep::repeats` says from the headers which extras must be read, and from the
checksums which tracks and which extras go. `Step::file_extras`, which runs once the movie is filed, reads those extras
with FFmpeg, asks the module, and files what stays. Nothing before that step changes.

**Tech Stack:** Rust (the workspace toolchain, no new crate), FFmpeg's `streamhash`, the stand-ins of
`crates/fake-tools`.

**Spec:** `docs/superpowers/specs/2026-12-30-repeated-extras-design.md` ("the design"). It amends
`2026-12-27-what-to-keep-design.md` ("the choices design"), 9.5.

**When:** line numbers are those of main `dd70c470`. PR krcm0209/lazymkv#156 (FFmpeg does `mkvmerge`'s work, 2 of 3) is
open and renames `Step::staged_ident` to `staged_header`; whoever is second merges main.

## Global Constraints

- Test first: each test is seen to fail before the code that makes it pass.
- Cargo on the Mac, below called `CARGO`: `env CI=1 RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH"
  LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`. Only `-p` for the crates a task changes, always
  `--locked --offline`, never `--workspace`, no target folder of another worktree. No clippy and no rustfmt on the Mac.
- A test that needs a run's time gives the stand-in a pause or holds it: a run can be over in 0 ms.
- Commits are signed through the global git config as it stands, on this branch, with no line that credits an agent.
  Before each one `scripts/phase0/check-names.sh` runs with the main checkout's `scripts/phase0/box.env` loaded.
- No title of the owner's discs, job ID, host, path or user name goes into the repository.
- `crates/core` stays pure. No new text that a user reads says "film".
- Nothing about an extra holds, delays or fails the movie. No file is replaced but one that the job itself filed and
  nobody has changed since (`is_own`).
- With extras left out, and for extras in which nothing repeats, every run, record, note and file stays as it is.
- Nothing is pushed, opened, merged or installed, and nothing on the share is changed, without the owner's word for it.
- Every subagent is given a `model`: sonnet for Tasks 1 and 5, opus for the rest.

## This plan's rulings

They go into `docs/phase5/what-to-keep.md` as KP6-E30 and on (Task 5).

| | Ruling, and what it costs if it is wrong |
|---|---|
| R1 | **FFmpeg writes the checksums to standard output, kept as `<t>/extra-streamhash.txt`.** Not `streamhash.txt`: that name says that a title's sound was measured, and an extra can be named an episode later. A file whose run ended with 0 and that has one checksum for each track is not made again. If wrong: a minute. |
| R2 | **A count that is missing rules nothing out**, as for the movie's sound. If wrong: an extra is read for nothing. |
| R3 | **An extra that is in the library in this filing never becomes a repeat.** So a filing that goes on after a stop does not take back what it has done. If wrong: two files where one would do. |
| R4 | **When the extra that stays cannot be filed, the choice is made again without it.** If wrong: a repeat is filed that the next filing removes. |
| R5 | **Two subtitle tracks are copies only when both or neither are marked as forced only.** If wrong: one small track too many. |
| R6 | **An FFmpeg that is missing, too old or fails costs a line in `job.log`, and the extra is filed whole.** A share that does not answer makes the job wait, as for every other step on an extra. |

## Review Focus

| | What could go wrong | Pinned by |
|---|---|---|
| 1 | The same scenes with and without a commentary have equal counts. Both must stay. | Task 2 `two_with_another_sound_both_stay`, Task 4 `the_same_scenes_with_a_commentary_are_filed_too` |
| 2 | The share stops answering while the extras are read. The job waits, then files each once. | Task 3 `a_share_lost_while_the_extras_are_compared_goes_on_later` |
| 3 | The extra that stays cannot be filed. The repeat must not be lost with it. | Task 4 `a_repeat_is_filed_when_the_other_one_cannot_be` |
| 4 | A job filed by the version before this one is filed again. No file is lost, and none is called "(2)". | Task 3 `an_extra_filed_with_every_track_is_made_again`, Task 4 `filing_again_takes_the_repeat_out_of_the_library` |
| 5 | `cancel` or a stop of the engine among the reads or right after the first extra. | Task 3 `a_cancel_while_the_extras_are_compared_ends_filed`, Task 4 `a_stop_after_the_first_one_files_no_repeat` |

## File structure

| File | What it is for |
|---|---|
| `crates/core/src/keep/repeats.rs` (new) | every rule: what is read, which tracks and extras go, the words |
| `crates/core/src/audio/pass.rs` | reads the checksums of every kind of track |
| `crates/core/src/tracks/layout.rs` | `keep_all` without the copies |
| `crates/tools/src/ffmpeg.rs` | the arguments |
| `crates/engine/src/steps.rs`, `extras.rs` | the reads, the order of the filing, the place in the library |
| `crates/core/src/report/{full,small}.rs` | the new file in a problem report |
| `corpus/scenarios/movie-extras-twice/` (new) | a made-up disc with the two faults |
| `crates/fake-tools/tests/repeats/mod.rs` (new) | whole jobs, as `mod repeats;` of `engine_extras.rs`, whose helpers it uses |

---

### Task 1: A checksum for every track

**Files:**
- Modify: `crates/core/src/audio/pass.rs` (beside `parse_streamhash`, ~473), `crates/tools/src/ffmpeg.rs` (~41)
- Modify: `crates/core/src/report/full.rs` (~165), `crates/core/src/report/small.rs` (`tool`, ~382)
- Modify: `crates/fake-tools/tests/layer2.rs`, `.github/workflows/ffmpeg.yml:240` (15 tests become 16)
- Test: in the same files

**Interfaces:**
- Produces: `pub fn track_hashes(text: &str, tracks: &[i64]) -> Result<BTreeMap<i64, String>, String>` in
  `core::audio::pass`: the checksum of each track ID, where stream k of the file is `tracks[k]`. It reads both forms
  that `stream_hashes` reads, for any kind of stream. `stream_hashes` and `parse_streamhash` go on reading sound alone.
- Produces: `pub fn track_hash_args(raw: &Path, tracks: &[i64]) -> Vec<String>` in `lazymkv_tools`.

- [ ] **Step 1: Write the failing tests**

```rust
// pass.rs
#[test]
fn every_kind_of_track_has_its_checksum() {
    let [a, b, c] = ["0", "1", "2"].map(|sign| sign.repeat(32));
    let old = format!("0,v,MD5={a}\n1,a,MD5={b}\n2,s,MD5={c}\n");
    let new = format!(
        "#format: stream checksums\n#version: 2\n#hash: MD5\n#media_type 0: video\n#media_type 1: audio\n\
         #media_type 2: subtitle\n0, 900, {a}\n1, 80, {b}\n2, 7, {c}\n"
    );
    let all = BTreeMap::from([(0, a), (1, b.clone()), (4, c)]);
    for text in [&old, &new] {
        assert_eq!(track_hashes(text, &[0, 1, 4]), Ok(all.clone()));
        assert_eq!(parse_streamhash(text, 2).unwrap_err(), "streamhash.txt holds 1 of 2 stream hashes");
        assert_eq!(track_hashes(text, &[0, 1, 4, 5]), Err("3 of 4 tracks have a checksum".to_string()));
    }
    assert_eq!(track_hashes(&new.replace("MD5", "SHA256"), &[0]), Err("0 of 1 tracks have a checksum".to_string()));
}

// ffmpeg.rs
#[test]
fn track_hash_args_name_each_track_and_write_to_standard_output() {
    let args = track_hash_args(Path::new("raw.mkv"), &[0, 2]);
    assert_eq!(args, ["-i", "raw.mkv", "-map", "0:0", "-map", "0:2", "-c", "copy", "-f", "streamhash", "-hash", "md5", "-"]);
}
```

In `small.rs`, `each_call_has_its_own_word` gets `("t01-00901/extra-streamhash.txt", "ffmpeg")`.

- [ ] **Step 2: See them fail**

Run: `CARGO test -p lazymkv-core -p lazymkv-tools --locked --offline -- checksum track_hash_args own_word`
Expected: does not compile, `track_hashes` and `track_hash_args` are not found.

- [ ] **Step 3: Implement**

`stream_hashes` and `track_hashes` share one reader that is told which kinds count; `HASH_LINE` then takes any letter
for the kind. `full.rs` gets the row `("<t>/extra-streamhash.txt", Out(MEASURED))` below the one for
`streamhash-ffmpeg.txt`, `small.rs` the name in the arm that gives `"ffmpeg"`.

- [ ] **Step 4: See them pass.** The same command, then both crates whole. Expected: no test fails.

- [ ] **Step 5: The real FFmpeg, in CI only**

`layer2.rs` gets one test. It uses `Copying`, `rip`, `vc1_film` and `TEXT` as they are:

```rust
/// The checksums that tell which extras repeat: the programs that ship give one for every kind of track, VC-1 too, for
/// which they have no parser.
#[test]
fn real_ffmpeg_gives_a_checksum_for_every_track() {
    let Some(copying) = Copying::new("layer2-track-hashes") else { return };
    let hashes = |raw: &Path, tracks: &[i64]| {
        let (args, out) = (track_hash_args(raw, tracks), copying.path("hashes.txt"));
        let ran = copying.env.run(|ctx| run_ffmpeg(ctx, &copying.ffmpeg, &args, &out, None, CEILING)).unwrap();
        ran.unwrap_or_else(|why| panic!("{why}: {}", read(&copying.path("hashes.txt.stderr"))));
        track_hashes(&read(&out), tracks).unwrap()
    };
    let raw = copying.rip(&[]);
    let all: Vec<i64> = (0..=i64::from(TEXT)).collect();
    let found = hashes(&raw, &all);
    assert_eq!(found.values().collect::<BTreeSet<_>>().len(), all.len(), "five tracks, five checksums");
    assert_eq!(hashes(&raw, &[3, 0]), BTreeMap::from([(0, found[&0].clone()), (3, found[&3].clone())]));
    let vc1 = copying.scratch.write_path("vc1.mkv", vc1_film(&[0, 42, 83]));
    assert_eq!(hashes(&vc1, &[0]).len(), 1);
}
```

`ffmpeg.yml` then expects `16 passed`.

- [ ] **Step 6: Commit** `feat: a checksum for every track of a file`

---

### Task 2: The rules

**Files:**
- Create: `crates/core/src/keep/repeats.rs`; modify `crates/core/src/keep/mod.rs` (`pub mod repeats;`)
- Modify: `crates/core/src/tracks/layout.rs:133` (`keep_all`), its test (~936), its caller `crates/engine/src/steps.rs:5174`
- Test: in `repeats.rs` and `layout.rs`

**Interfaces:**
- Produces, all in `core::keep::repeats`:

```rust
/// How far the lengths of two files may differ when they are the same extra. The engine's `SAME_LENGTH_S` becomes this.
pub const SAME_LENGTH_S: f64 = 0.1;
/// One track of a rip that the scan's stream `stream` stands for.
pub struct RipTrack { pub stream: u32, pub id: i64, pub kind: StreamKind, pub codec: String,
    pub language: Option<String>, pub forced: bool, pub counts: Counts }
/// The rip of one extra as the job folder describes it. `name`: TheDiscDB's, with the kind that goes with it.
pub struct Rip { pub key: String, pub seconds: f64, pub name: Option<(ExtraKind, String)>, pub tracks: Vec<RipTrack> }
impl Rip {
    pub fn new(key: &str, name: Option<(ExtraKind, String)>, title: &Title, staged: &VerifyReport, file: &MkvmergeIdent) -> Rip
}
/// MD5 by track ID.
pub type Sums = BTreeMap<i64, String>;
/// The keys of the rips whose counts leave open that something in them repeats.
pub fn to_read(rips: &[Rip], answers: &Answers) -> BTreeSet<String>;
/// The streams of `rip` that are left out as copies of another one.
pub fn copies(rip: &Rip, sums: &Sums, answers: &Answers, work: &Wanted) -> BTreeSet<u32>;
/// An extra that repeats the extra `of`, which `lacks` subtitles in these languages.
pub struct Repeat { pub of: String, pub lacks: Vec<String> }
#[derive(Default)]
pub struct Choice {
    /// By the key of the extra that goes.
    pub repeats: BTreeMap<String, Repeat>,
    /// The name that an extra without one takes over, by its key.
    pub names: BTreeMap<String, (ExtraKind, String)>,
}
/// `read`: the rips with their checksums, in plan order. `there`: those that are in the library in this filing.
pub fn choose(read: &[(&Rip, &Sums)], there: &BTreeSet<String>, answers: &Answers, work: &Wanted) -> Choice;
/// Why a repeat is left out: `name` is the file name, without its ending, of the one that stays.
pub fn same_words(name: &str, lacks: &[String]) -> String;
/// The line for job.log about `copies`; None when there are none.
pub fn copies_words(rip: &Rip, copies: &BTreeSet<u32>) -> Option<String>;
```

- Produces: `pub fn keep_all(title: &Title, staged: &VerifyReport, copies: &BTreeSet<u32>) -> Layout`.

**The rules, exactly:**

- *Alike* (`to_read`): the same kind and codec, and frames and bytes equal where both files say them (R2).
- `to_read` takes a rip when two of its sounds are alike and `same_track_twice` is `LeaveOut`, or two of its subtitle
  tracks of one language are alike and `further_subtitles` is `LeaveOut`. It takes both rips of a pair when their
  lengths differ by at most `SAME_LENGTH_S`, their pictures are alike one by one (at least one), each sound of one is
  alike to a sound of the other and the other way round, and they do not have two different names.
- `copies`, sound (`LeaveOut` only): of the tracks with one checksum the first stays whose language
  `Languages::of_sound(answers, work)` contains, else the first. Subtitles (`LeaveOut` only): of the tracks with one
  checksum, one language (`norm_lang`) and one `forced` the first stays.
- Two rips are *the same* when lengths and names pass as above, the checksums of their pictures are equal in order, and
  the sets of their sounds' checksums are equal. A track without a checksum makes a rip the same as none.
- A *covers* B when each subtitle track of B in a chosen language (`Languages::of_subtitles` contains it, or it has no
  language) is in A with the same checksum, language and `forced`.
- `choose` goes through `read` in order with a list of those that stay. When one that stays is the same and covers the
  new one, the new one is a repeat of the first such. Otherwise each one that stays, is not `there`, is the same and is
  covered by the new one becomes a repeat of it, together with that one's own repeats, and the new one takes the place of
  the first of them. A new one that is `there` is never a repeat. After each step a name of the one that goes passes to
  the one that stays when that has none, and counts from then on.
- `lacks` is worked out at the end against the one that stays: the languages, each once and in track order, of the
  repeat's subtitle tracks that are not in it.

- [ ] **Step 1: Write the failing tests** in `repeats.rs`. A builder `rip(key, seconds, name, &[(kind, language, sum)])`
  gives each track the counts `frames: 100, bytes: 1000`, and the `Sums` by position. `answers` keeps the user's
  languages `eng` for sound and subtitles and leaves out both kinds of copies.

```rust
#[test]
fn one_of_several_equal_sounds_stays() // [fra x, eng x, eng x, eng y], subtitles [eng s, eng s, fra s]
    // copies == {1, 3, 6}: stream 1 is the French x, 3 the second English x, 6 the second English s
    // with same_track_twice Keep: {6}; with further_subtitles Keep: {1, 3}
    // [fra x, deu x]: copies == {2}, no language of the user's, so the first stays
    // the second English s marked as forced: copies == {1, 3}
#[test]
fn only_what_may_repeat_is_read()
    // two alike sounds: read; one sound: not; two with other bytes: not; two where one says no bytes: read
    // two rips with alike pictures and sounds: both; 0.2 s apart: none; named "A" and "B": none; "A" and none: both
    // two subtitle tracks alike in two languages: not read; in one: read
    // both answers Keep and nothing alike between the rips: none is read
#[test]
fn the_first_one_stays_when_both_have_the_chosen_subtitles()
    // a: subtitles eng s1, fra s2, unnamed; b: jpn s3, eng s1, name (Featurette, "Making of")
    // repeats == {b: Repeat { of: a, lacks: ["Japanese"] }}, names == {a: (Featurette, "Making of")}
#[test]
fn the_one_with_all_the_chosen_subtitles_stays()
    // the same with eng and jpn chosen: b has no fra, a no jpn, which is chosen, so b covers a
    // repeats == {a: Repeat { of: b, lacks: ["French"] }}, names is empty
    // eng, fra and jpn chosen: nothing repeats
    // SubtitleLanguages::Every: nothing repeats; a and b with the same subtitles: b goes, lacks is empty
    // b with a track that has no language and that a lacks, with eng chosen: a does not cover b, so a goes and b stays
#[test]
fn two_with_another_sound_both_stay()
    // the same picture, the same counts, another checksum of the sound; and a rip that lacks a checksum
#[test]
fn two_names_are_two_extras()
    // a "One", b "Two": nothing repeats. a unnamed, b "One", c "Two", all equal: b goes to a, a takes "One", c stays
#[test]
fn a_later_one_that_covers_two_takes_both()
    // eng and fra chosen; a: eng s1; b: fra s2; c: eng s1, fra s2: a and b are repeats of c
#[test]
fn what_is_in_the_library_is_no_repeat()
    // a and b as in the first case with there == {b}: b covers a, so a is a repeat of b
    // there == {a, b}: nothing repeats
#[test]
fn the_words_say_what_is_missing()
    // same_words("Making of", &[]) == "same picture, sound and subtitles as Making of"
    // ["Japanese"]: "same picture and sound as Making of; only its Japanese subtitles are missing there"
    // three: "...; only its French, German and Japanese subtitles are missing there"
    // copies_words with {1, 3, 6}: Some("left out 2 sound tracks and 1 subtitle track that are copies of others")
    // {1}: Some("left out 1 sound track that is a copy of another"); {}: None
```

In `layout.rs`, `an_extra_keeps_every_track_the_rip_has` passes `&BTreeSet::new()`, and a second call with
`&BTreeSet::from([1, 4])` gives the same layout without the streams 1 and 4, in which stream 2 is the default sound.

- [ ] **Step 2: See them fail.** Run: `CARGO test -p lazymkv-core --locked --offline -- keep::repeats
  an_extra_keeps_every_track`. Expected: does not compile, `repeats` is empty.
- [ ] **Step 3: Implement** the module and `keep_all`. `extra_layout` passes an empty set for now. Languages are said by
  `lang::language_name`, else by their code.
- [ ] **Step 4: See them pass**, then `CARGO test -p lazymkv-core --locked --offline` and
  `CARGO check -p lazymkv-engine --locked --offline`. Expected: no test fails, the engine compiles.
- [ ] **Step 5: Commit** `feat: the rules for extras that only repeat`

---

### Task 3: An extra holds each sound once

**Files:**
- Create: `corpus/scenarios/movie-extras-twice/`, `crates/fake-tools/tests/repeats/mod.rs`
- Modify: `crates/fake-tools/tests/engine_extras.rs` (`mod repeats;`)
- Modify: `crates/engine/src/steps.rs` (`ExtrasWork` ~1526, `file_extras` ~4925, `file_extra` ~4989, `extra_layout`
  ~5165, `place_for`, `place_extra` ~5339), `crates/engine/src/extras.rs` (`place_of`, `SAME_LENGTH_S`)

**Interfaces:**
- Consumes: Tasks 1 and 2; `run_ffmpeg`, `pass_ceiling`, `job_work`, `Step::{usable, ctx, started, ended_from_file,
  not_run, staged_file, roots_answer, extra_failed}`.
- Produces: `fn read_extras(&self, work: &ExtrasWork<'_>, plan: &Plan, extras: &[&PlannedTitle]) ->
  Result<Compared, StepResult>` with `struct Compared { rips: Vec<Rip>, sums: BTreeMap<String, Sums>, answers:
  Option<Answers>, work: Wanted }`. Err is `ShareLost` alone. An extra whose header cannot be read has no `Rip`, one
  that was not read no `Sums`. Without readable answers nothing is read.
- Produces: `struct OneExtra<'a> { extra: &'a PlannedTitle, path: &'a dyn Fn(Option<u32>) -> NamedPath, named: bool,
  copies: BTreeSet<u32>, repeats: Vec<String> }`, which `file_extra(&self, work, one: &OneExtra<'_>, made)` takes in
  place of its three arguments. `repeats` is empty until Task 4.
- Changes: `place_of(path, named, mine: &[Look], look)`: a found file is this extra when it is like any of `mine`.
  `extra_layout` gives two looks, the one of the new layout first and the one with every track second.
- Changes: `place_extra(…, own: &[FiledFile], …)` hands `own` to `place_with` in place of `&[]`.

**The scenario**, over `movie-direct` and `movie-extras`: `scan.txt`, `rip-01.txt` to `rip-03.txt` (without the line
that removes a track), `ident-01.json` to `ident-03.json` with `tag_number_of_frames` and `tag_number_of_bytes`, the
`partial-ident-*.json` as the new files should be, `whole-ident-*.json` with every track, `hashes-01.txt`,
`hashes-02.txt`, `hashes-02-commentary.txt`, `mkvmerge.json`, `ffmpeg.json` (that of `movie-direct` and one answer for
`["streamhash", "title_t01.mkv"]` and one for `title_t02.mkv`), and `thediscdb-extras.json`.

| Title | Length | Tracks | TheDiscDB |
|---|---|---|---|
| `t01-00901` | 5:00 | picture P; AC-3 `eng` S three times; PGS `eng` E, `fra` F | not described |
| `t02-00902` | 5:00 | picture P; AC-3 `eng` S three times; PGS `jpn` J, `eng` E | Featurette "Making the Movie" |
| `t03-00903` | 3:00 | picture Q; AC-3 `eng` T once | Trailer "Teaser" |

- [ ] **Step 1: Write the failing tests** in `repeats/mod.rs`. `twice()` is the harness with extras kept, and
  `two_names()` the same with `t01` described by TheDiscDB as an extra "Another One". Two names are two extras, so these
  tests stay true after Task 4. All but the last use `two_names()`.

| Test | What it asserts |
|---|---|
| `an_extra_holds_each_sound_once` | the last `--audio-tracks` of `t01` and `t02` is `1`, of `t03` `1`; `--subtitle-tracks` of `t01` is `4,5`; `1:yes` follows `--default-track-flag`; two runs with `streamhash`, none for `t03`, both after the movie's remux; `job.log` has `t01-00901: left out 2 sound tracks that are copies of others` once; no note |
| `with_both_answers_on_keep_every_track_stays` | settings `same_track_twice` and `further_subtitles` `keep`: no run with `streamhash`, `--audio-tracks` is `1,2,3` |
| `an_extra_that_cannot_be_compared_is_filed_whole` | `streamhash` of `t01` with exit code 1, and in a second round the stand-in `ffmpeg` deleted when the movie is remuxed: the job is `Filed`, `--audio-tracks` of `t01` is `1,2,3`, `job.log` has one line `t01-00901: its tracks were not compared: ` with the reason, no note |
| `a_share_lost_while_the_extras_are_compared_goes_on_later` | `lose_at_spawn(["streamhash", "title_t01.mkv"])` with exit code 1 loses the staging root: `AwaitingShare`, the message begins with `t01-00901: `; once it is back the job is `Filed`, each extra is there once, the movie is remuxed once |
| `a_cancel_while_the_extras_are_compared_ends_filed` | the first `streamhash` hangs (`hang_after_line` 0), then `cancel`: `Filed`, the movie is there, no extra, three notes `it was stopped`, no `its tracks were not compared` |
| `a_second_filing_does_not_read_again` | `refinalise` as another movie: `Filed`, still two runs with `streamhash`; with `extra-streamhash.txt.exit.json` of `t01` deleted before it, three |
| `an_extra_filed_with_every_track_is_made_again` | first filing with a failing `streamhash`, then `refinalise` as the same movie with a good one: the same names, `--audio-tracks` of the last remux of `t01` is `1`, two remuxes of `t01` and one of `t03`; `t02`'s file, which the user has changed meanwhile, is left as it is |
| `an_extra_filed_with_every_track_is_known_on_a_second_disc` | `twice()` with `hashes-02-commentary.txt`, so that `t01` has no name. It stands in the library with the header `whole-ident-01.json`: a second rip leaves it out as `is already there and is the same` |

- [ ] **Step 2: See them fail.** Run: `CARGO test -p fake-tools --test engine_extras --locked --offline -- repeats::
  --test-threads=2`. Expected: `an_extra_holds_each_sound_once` fails with `1,2,3`.
- [ ] **Step 3: Implement**
  - `file_extras`: the extras that are not left out are read first (`read_extras`), then filed as today, each with
    `copies(…)` of its rip. `copies_words` goes to `job.log` once for each extra, before its filing.
  - A read: `track_hash_args` of the rip's track IDs, recorded as `<t>/extra-streamhash.txt` with its `run` and `ended`
    lines, under `pass_ceiling` of the title's seconds. FFmpeg is looked for before the first read. A failure goes
    through `extra_failed` with the staging root alone: `Lost` ends the step, `LeftOut` is the line of R6, `Stopped`
    ends the reading and `file_extra` says the rest.
  - `file_extra`: where `own_at` finds the job's own file, its header is read (`FOUND_IDENT`). Only when that reads and
    has other tracks than the first look is the extra made again, over its own file. Its doc comment, "every remux of an
    extra gives the same file", changes with it.
- [ ] **Step 4: See them pass**, then the whole of `engine_extras` and `CARGO test -p lazymkv-engine --locked --offline
  -- --test-threads=2`. Expected: no test fails, and none of the old ones was changed but `extras.rs`'s `placed`, which
  passes `&[look(300.0, 1)]`.
- [ ] **Step 5: Commit** `fix: an extra holds each sound once`

---

### Task 4: An extra that repeats another is filed once

**Files:**
- Modify: `crates/engine/src/steps.rs` (`file_extras`, `found_at` ~5215, `extra_ended` ~5055)
- Test: `crates/fake-tools/tests/repeats/mod.rs`

**Interfaces:**
- Consumes: `choose`, `same_words`, `Compared`, `OneExtra`.
- Produces: nothing for later tasks.

**The order in `file_extras`:**

1. The number of each unnamed extra is counted over the plan first, as today.
2. `there` begins as the extras with an entry in `filing.json`.
3. The first open extra in plan order that is no repeat by `choose` is filed, under the name it takes over if it has
   none. In the library is what ended in `Ok` or in `NoPlace`.
4. If it is there, it goes into `there`, and each of its repeats ends in `NotFiled::NoPlace` with `same_words` and the
   path of that file. If not, its rip leaves the comparison and `choose` is asked again (R4).
5. Until no extra is open. Each one tells `is_over` for its remux, as today.

A repeat's own earlier file at a path that the extra may take is `Found::ThisExtra` when it is unchanged (`own_at`), and
is among `own` of `place_extra`. In `extra_ended` a `NoPlace` whose earlier path was given away has no file.

- [ ] **Step 1: Write the failing tests**

| Test | What it asserts |
|---|---|
| `an_extra_with_the_same_picture_and_sound_is_filed_once` | the library has the movie, `Featurettes/Making the Movie.mkv` and `Trailers/Teaser.mkv`; `t01` is recorded at the first, `t02` nowhere; the one note is `t02-00902: left out: same picture and sound as Making the Movie; only its Japanese subtitles are missing there`; remuxes `[1, 1, 0, 1]`; the message `filed` says `with 2 extras` |
| `the_extra_with_the_chosen_subtitles_stays` | subtitles in `eng` and `jpn` chosen: `t02` is there, the note is on `t01` and names `French`. With `eng`, `fra` and `jpn` both are there, `t01` as `Other/Extra 01 (5 min).mkv`, and there is no note |
| `the_same_scenes_with_a_commentary_are_filed_too` | `hashes-02-commentary.txt`: both are there, no note |
| `a_repeat_is_filed_when_the_other_one_cannot_be` | `t01`'s remux ends with 2: `t02` is at `Featurettes/Making the Movie.mkv`, the one note is on `t01` |
| `a_stop_after_the_first_one_files_no_repeat` | the engine stops with `t01` placed and `t03`'s remux hanging; after the restart the library and the notes are those of the first test, and `t01` is remuxed once |
| `filing_again_takes_the_repeat_out_of_the_library` | first filing with a failing `streamhash` files all three, `t01` as `Other/Extra 01 (5 min).mkv`; `refinalise` with a good one gives the library of the first test, without a `(2)` and without the folder `Other`; the bytes at `Making the Movie.mkv` are those of `t01`'s remux; `t02` has no file in the record. When the user has changed `Making the Movie.mkv` meanwhile, it stays, `t01` is beside it as `Making the Movie (2).mkv`, and the note `old_file_kept` names it |
| `a_second_disc_files_neither_of_the_two` | the same disc ripped again: the library is unchanged, three notes |
| `extras_of_a_show_repeat_too` | `tv-extras` with two extras made equal by their headers and checksums: one is there, under the season's name |

- [ ] **Step 2: See them fail.** The command of Task 3, Step 2. Expected: the first test fails, since `t02` is there too.
- [ ] **Step 3: Implement** the order above.
- [ ] **Step 4: See them pass**, then the whole of `engine_extras`, `engine_pace` and `CARGO test -p lazymkv-engine
  --locked --offline -- --test-threads=2`. Expected: no test fails.
- [ ] **Step 5: Commit** `fix: an extra that only repeats another is left out`

---

### Task 5: The real disc and the notes

**Files:**
- Modify: `docs/phase5/what-to-keep.md` (the part on pull request 6 and a new part after "The expected times with
  extras"), `docs/superpowers/specs/2026-12-27-what-to-keep-design.md` (9.5 and KC-16),
  `docs/superpowers/specs/2026-10-04-lazymkv-design.md` (6.4's "Extras", 8.9's "Extras"), `docs/phase2/engine.md`
  (~382), `docs/phase5/problem-report.md` (~33)

- [ ] **Step 1: The rules on the real disc.** Read-only, on the Mac, with nothing written to the share. A test that is
  not committed builds the eight `Rip`s of the real disc from FFprobe's headers of its rips, reads what `to_read` names
  and prints `copies` and `choose`. Expected: three repeats, five files of about 1,330 MB together, and each of the
  three that stay has TheDiscDB's name. The deleted scenes with and without the commentary both stay.
- [ ] **Step 2: The notes.** The new part says what was wrong, what it does now, the figures of Step 1 by slug alone,
  what was tested, the rulings KP6-E30 to E35 (R1 to R6) and the calls of the design, and that the owner approved the
  change to KP6-R11. KP6-R11 and "**Every track**" get "(since 2026-12-30: ...)" beside them. "Known limits"
  loses "A second copy of a DVD extra is a second extra" and gets: the expected time in the library does not count the
  reading; an extra that was not compared is not recognized on a second disc when the first has it without its copies.
- [ ] **Step 3: The designs and the lists of files** say the same in one sentence each, with the date.
- [ ] **Step 4: Check.** `check-names.sh` ends with 0, `git log main..HEAD --format='%G? %an <%ae>%n%B'` shows `G` and
  the owner alone for each commit, and `grep -rnE "keeps (all its|every) track|with every track" docs/phase5 docs/superpowers/specs` finds no sentence that is no longer true.
- [ ] **Step 5: Commit** `docs: extras that only repeat`

Then the owner is asked, by name, for the push and the pull request. CI does the whole runs on three systems.
