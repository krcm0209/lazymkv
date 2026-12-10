# Agent Mode Step 4, Pull Request 1: The Map Builder — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** lazymkv can turn an agent's answers and the logs of its menu sessions into a v1 menu map, by plain code, and
makes byte for byte the maps the trial's Python made from the same answers and sessions.

**Architecture:** The rules are pure code in `lazymkv-core::menu` (the log reader, the answer forms, the comparison
of two readings, the merges, the map's written form). The file work is in `lazymkv-tools::menu_build` (reading a
session folder that a disc's program could write to, cutting a label's picture, writing the map folder whole or not
at all). One developer verb, `lazymkv-dev menu build`, runs the stages on stored material. Nothing in this pull
request starts a process, a session or an agent, and the engine is not touched.

**Tech Stack:** Rust (the workspace's pinned toolchain), `serde_json`, `unicode-normalization`, and the `png` crate
the workspace already ships (question 3). Python 3 and the spike's tools only for the private proof on the Mac.

**Spec:** `docs/superpowers/specs/2026-12-04-menu-agent-mode-design.md`, part 12 "Step 4" with parts 8.3, 8.4 and
8.5 and the calls AD-5, AD-7 to AD-10, AD-20 and AD-26. The map's form is `docs/menu-maps/format.md`.

**The reference:** the trial's Python, frozen at `09ae190` on the local branch `claude/agent-mode-windows` (never
pushed): `experiments/menu-spike/menu/{logparse,menumap,merge_result,labelimg,replay,pngio}.py`,
`experiments/menu-spike/agentmode/{forms,confirm,roletext,guard,runner}.py` and
`experiments/menu-spike/crawler/text.py`. Where this plan and the reference differ on a spelling, a limit or an
order, the reference decides, because the proof compares bytes. The code is written anew (AD-20); nothing is copied.

## Three questions for the owner

The plan goes ahead on the recommended answer of each; an answer in review changes it.

1. **Step 4 in two pull requests?** Recommended: yes. This plan builds the map builder, proven on the Mac from the
   trial's stored answers and sessions: no agent, no tokens, no mini PC. A second pull request builds the menu tool,
   the replayer and the three briefs and is proven on the mini PC; its plan is written after this one's stop. Cost:
   one more plan to approve and one more stop. The other answer, one pull request, costs more: about twice the code
   in one review, and the whole step waits for the mini PC, which phase 3's acceptance holds for some days.
2. **Which maps prove the builder?** The design says "the 13 maps". Those 13, the answer key, were made by the older
   rules, which the design itself replaced (the blind checker of AD-7, the third reading, the text recognition guard
   of AD-8). Recommended: the 18 maps of the trial's second run (13 mapped discs and 5 unmapped, frozen at
   `09ae190`). They were made by exactly the mode's rules and every input is stored. The builder must make each
   `menu-map.json` and each script byte for byte and each label picture pixel for pixel. Cost: the builder is proven
   equal to the trial's Python, not to the answer key; what the trial missed (2 of 11 discs) the builder misses too.
   The other answer needs the older rules written in Rust as well, which nothing would use. The 13 key maps stay the
   replayer's proof in pull request 2 (317 entries on the mini PC).
3. **May `lazymkv-tools` use the `png` crate?** A label's picture has to be read, cut and written. Recommended: yes.
   `png` is already in the workspace and in the release (`lazymkv-ocr` uses it). Cost: one line in `Cargo.lock` (a
   new edge, no new package and no new version). The other answer is a PNG reader and writer of lazymkv's own over
   `miniz_oxide`, about 250 lines more to review and to keep safe against bad files.

## What was found while planning

- **No Rust code writes a map.** `core::menu` reads, validates and ties. The only writer is the spike's Python. Its
  form is UTF-8 never escaped, indent 1, known keys in a fixed order, one trailing newline, and
  `crates/core/src/menu/fixtures/menu-map-v1.json` is a byte copy of what it writes: a public byte test for the new
  writer.
- **The mode's builder is three pieces of Python:** the explorer merge of the older tooling, unchanged; the blind
  check with the third reading, the split label and the guard; and the replay's promotion. The older checker merge
  and its label settling are not part of the mode.
- **The stored material:** the trial's second run kept, for each of its 18 discs, every role's answer, every named
  session's `log.txt` and `script.txt`, the check sessions, the pictures, the recognised lines of the guard and the
  three replay sessions of each confirmed entry. No map of a middle stage is stored, so the proof compares the end
  state. Four earlier tries by the same rules (3 discs and 1 disc, at `762b5dd`) are stored the same way. The first
  run's 13 are not a reference: its rules changed afterwards (round 2).
- **Two sentences disagree with what was run.** The design's 8.3 says a claim whose session shows no effect "gives no
  choice"; the trial's approved rule keeps it as a choice at `read` with no effect and a note, and it can never get a
  role. `format.md` says the writer leaves `differs_from_play` null when an effect is null; the Python writes `true`
  for a new choice without an effect. The builder follows what was run (MB-4) and Task 3 corrects the sentence in
  `format.md` to what the stored maps show.
- **Some notes are spelled by Python.** A failed check writes notes such as `label read as '…'` with Python's
  `repr` of the reading, and a new label writes `label was "…"` with a JSON string. Byte equality therefore needs
  Python's `repr` of a string in Rust (MB-17).
- **Text recognition is a process of its own.** Only `lazymkv-ocr` may link the recognition engine (a CI check), and
  its one command line reads a subtitle stream. The trial read menu frames with a verb that is not on `main`. The
  builder therefore takes the recognised lines as input (MB-8).
- **A session folder is not trusted.** A disc's program can write there. The Python reads every file from it as a
  plain file with one link, never through a link, under a size limit. The Rust keeps all of that (MB-10).

## Global Constraints

- The repository is public: no disc title, person's name, host, share or user name in any committed file, commit
  message or pull request text. A disc is `disc-NN` or nothing. The owner's data under `~/lazymkv-menu-spike/` is only
  read; writing is allowed only under `~/lazymkv-menu-spike/out/agent-mode-builder/`. Nothing of it is copied into
  the repository.
- **Every test's data is made up.** No line of a stored log, no label, no reading, no recognised text and no script
  of a real disc goes into a test, a fixture, a comment or a document. A made-up log is written by hand from the
  line formats in Task 1.
- **No new code prints, logs or puts into an error a label, a reading or a recognised line.** Output names ids,
  counts, levels and the fixed reason words.
- Commits are signed with the owner's key through the global git config, as `krcm0209
  <17315774+krcm0209@users.noreply.github.com>`; never `--no-gpg-sign` or `--no-verify`; no agent attribution in a
  commit or in pull request text. `git log -1 --format='%G? %an <%ae> %cn <%ce>%n%B'` must show `G`.
- Nothing is pushed and no pull request is opened without the owner's word. This plan needs nothing on the mini PC
  and touches nothing there. No download.
- No new crate. `Cargo.lock` changes by the one edge of question 3 and nothing else.
- **Nothing that exists changes its behaviour.** `core::menu::{read, validate, effects_equal, map_level}`, the roles
  and the tie give what they give on `main`; the 49 shared cases stay 49 and pass; the engine, `lazymkvctl`, the
  settings and every job file are untouched. `lazymkv-dev`'s other verbs print what they print today.
- This plan starts no session and runs no disc's Java anywhere. The proof reads stored sessions.
- The limits are constants with the trial's values: an answer 1,048,576 bytes, 200 characters a string, 400 items a
  list; a script 1,048,576 bytes; a log 64 MiB; a picture file 64 MiB and 4,096 pixels a side; a label 200
  characters; 3 agreeing replays.
- Cargo on the Mac is always run as `CARGO`, which stands for `env CI=1 RUSTUP_AUTO_INSTALL=0
  PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`, with `--locked
  --offline`. The workspace run is `CARGO test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast
  -- --skip real_mkvmerge`; when other sessions load the Mac, the engine's stand-in tests are run again with
  `-- --test-threads=2`. There is no clippy and no rustfmt on the Mac; CI runs neither.

## Early stops

Each is written to the ledger and sent to the owner with its facts; nothing after it runs without an answer.

- **S1.** A stored run's map cannot be made equal and the cause is not a fault of the new code (the Python's result
  rests on something that is not stored).
- **S2.** The work needs a new crate, a second change to `Cargo.lock`, or a change to what `core::menu`'s reader,
  roles or tie give.
- **S3.** A rule of the reference is found to confirm something the design's part 8.5 forbids.
- **S4.** A test cannot be written without text from a real disc.

One stop always happens: after the whole-branch review (Task 10), before any push.

## The planner's rulings

Each with what it costs if wrong. None is ruled on by the owner yet.

- **MB-1 (two pull requests).** Question 1's recommended answer. Cost: as said there.
- **MB-2 (the proof's maps).** Question 2's recommended answer. Cost: as said there.
- **MB-3 (`png`).** Question 3's recommended answer. Cost: as said there.
- **MB-4 (the rules are the trial's as run).** Where the design's words and the trial's frozen rules differ, the
  builder does what was run and passed: a claim without an effect is a choice at `read` with a note; a reading of
  the one word `on` under a heading that reads as the map's label settles as that label (round 2); an empty Play
  label is stored as `[no text]`. Cost: the design's part 8.3 is looser than the code; the notes say so.
- **MB-5 (where the code lives).** Rules in `lazymkv-core::menu`, files in `lazymkv-tools::menu_build`, the verb in
  `lazymkv-dev`. Cost: none known; the engine already depends on all three.
- **MB-6 (the map in memory is a JSON value).** The builder holds a map as `serde_json::Value`, as the Python holds a
  dict, and checks it with the existing `validate` before every save. Cost: less help from the type system than
  `MenuMap` would give. In return a number keeps its spelling (`12` stays `12`), an unknown key survives, and byte
  equality does not depend on a second set of types.
- **MB-7 (`made` is the caller's).** The builder writes the `made` block it is given and adds nothing. Cost: the
  design's part 10 ("the map records that an agent made it and with which briefs") is met only as far as the caller
  fills it; step 5 decides the fields. The trial's maps say `agent-explorer` and hold no brief's identity.
- **MB-8 (the guard takes lines).** For each choice the guard applies to, the builder is given the lines lazymkv's
  text recognition read from the frame, plain and inverted, and looks for the role words itself. Cost: running the
  recognition on a frame (a new mode of the `lazymkv-ocr` worker) is still to be built, in pull request 2 or step 5.
- **MB-9 (no lock file).** The Python locks a map folder against a second tool. The builder does not: one process
  owns a job's map. Cost: two processes given one folder could overwrite each other's save.
- **MB-10 (untrusted reads).** Every file taken from a session or a role folder is read only when it is a plain file
  with one link, not reached through a link or a reparse point, and within its limit; anything else counts as
  unreadable. Cost: none known.
- **MB-11 (how two readings agree).** NFKD, characters of a combining class other than 0 dropped, lower-cased as Rust
  does it plus `ß` to `ss` and final sigma to sigma, every run of white space one space, trimmed; both non-empty and
  equal. Python folds case by a longer table. Cost: two readings that differ only by one of the rarer folds count as
  different, which is a miss and never a wrong role.
- **MB-12 (replays come in as folders).** `apply_replays` is given each entry's replay sessions and their exit codes;
  running them is pull request 2's. Cost: none known.
- **MB-13 (a developer verb).** `lazymkv-dev menu build INPUTS --out DIR` runs every stage the inputs allow. The
  inputs file names folders and files; it is the only place that knows a layout. Cost: one more verb and one more
  small form to keep.
- **MB-14 (a whole map or none).** The map folder is made new by `create_map`; every later stage checks the whole map
  before it writes, writes the map file through a temporary file and a rename, and stages scripts and pictures so
  that a refused merge leaves the folder as it was. Cost: none known.
- **MB-15 (the documents).** `docs/menu-agent/answer-format.md` for the three answer forms; the notes in
  `docs/menu-agent/step-4-map-builder.md`, in the form step 3's notes have; `docs/menu-maps/format.md` says that
  lazymkv writes maps too. Cost: none known.
- **MB-16 (the tries count as extra).** The 4 stored tries at `762b5dd` are built as well; a difference there is
  examined and reported, and is a failure of the proof only when the same rule decides one of the 18. Cost: none
  known.

- **MB-17 (Python's spelling of a string).** `py_repr` gives what Python 3's `repr` gives for a string: single
  quotes unless the text holds `'` and no `"`, a backslash before the quote in use and before a backslash, `\n`,
  `\r`, `\t`, and `\xNN`, `\uNNNN` or `\UNNNNNNNN` for a character Python does not call printable, taken as
  the Unicode categories Cc, Cf, Cs, Co, Cn, Zl, Zp and Zs other than the space. Cost: a rare character whose
  category differs between the two Unicode tables spells one note differently, which the proof would show; a note
  decides nothing.

## Review Focus

Five conditions the spec implies and that are most likely to bite. Each has its test in the task named.

1. **A session folder a disc's program tampered with:** `log.txt` is a link, has a second link, is over the limit, or
   is not UTF-8. The claim gets no effect, nothing outside the folder is read, nothing panics. Tasks 1, 4, 5.
2. **An answer that is nearly right:** an unknown key, a string of 201 characters, a control character, a number
   that is not a number, an id twice, 401 items, a file one byte over the limit. The role's answer is refused with
   the form's sentence and no map is written. Tasks 2, 8.
3. **A claim that points outside its sessions:** a session name that is not `e` and three digits, a session folder
   that does not exist, a script that cannot be read. The claim is dropped and counted; the rest is merged. Task 5.
4. **A refused merge:** the map folder, its scripts and its pictures are byte for byte what they were. Tasks 5, 6, 7.
5. **A role that must not be confirmed:** the role word is not in the recognised lines; the checker saw two
   highlights; the third reading turns the label into another choice's label; one of a stream's choices stays at
   `read`. The choice stays where it was, with the reference's note. Tasks 6, 8.

## Models

| Task | Implementer | Reviewer |
|---|---|---|
| 1 the log | sonnet | opus |
| 2 the answer forms | sonnet | sonnet |
| 3 the text and the written form | sonnet | opus |
| 4 untrusted reads and pictures | sonnet | opus |
| 5 the explorer merge | opus | opus |
| 6 the blind check | opus | opus |
| 7 the replays | sonnet | sonnet |
| 8 the verb and the documents | sonnet | sonnet |
| 10 whole-branch review | | opus |

Tasks 0, 9 and 10 are the controller's. Only the controller reads the owner's data.

---

### Task 0: The ledger, the reference, the baseline (the controller)

- [ ] **Step 1:** The plan's workspace and ledger (the subagent-driven-development skill's `sdd-workspace`), with
  the owner's answers to the three questions as its first entries.
- [ ] **Step 2:** The reference, exported read-only into the workspace (which git ignores): `git archive
  claude/agent-mode-windows experiments/menu-spike/menu experiments/menu-spike/agentmode
  experiments/menu-spike/crawler/text.py`, unpacked under `<workspace>/reference/`. Every implementer's brief names
  that folder. `git status --short` shows nothing of it.
- [ ] **Step 3:** The baseline: the workspace run of Global Constraints on the branch's head. Record passed, failed,
  ignored. A failure here that `main` also has is recorded, not fixed.

### Task 1: The log (`lazymkv-core`)

**Files:**
- Create: `crates/core/src/menu/log.rs`
- Modify: `crates/core/src/menu/mod.rs` (the module line and the re-exports)

**Interfaces:**
- Consumes: `core::menu::Effect`.
- Produces:

```rust
pub const AUDIO_NONE: i64 = 255;
pub const SUBTITLE_NONE: i64 = 4095;
pub const CLOCK_RUNNING: f64 = 1.0;

/// What the builder needs of one session's log. Fields as the reference's parsed log has them.
pub struct SessionLog { /* states, keys, shots, picture checks, playlist events, waits, the two registers' lines */ }

/// Never fails: a line that is not one of the known kinds is skipped. `bytes` need not be UTF-8.
pub fn parse(bytes: &[u8]) -> SessionLog;
/// The effect of the session, or the reason there is none, in the reference's words.
pub fn effect_of(log: &SessionLog) -> Result<Effect, &'static str>;
/// The name (no extension) of the last shot before the log's last ENTER key press.
pub fn default_shot(log: &SessionLog) -> Option<String>;
/// The changed area (x0, y0, x1, y1) of the last picture check before that shot that is not the shot's own.
pub fn area_before(log: &SessionLog, shot: &str) -> Option<(i64, i64, i64, i64)>;
```

The line formats (every line starts with `[` seconds `] `):

```text
[   20.000] STATE(script) title=1 playlist=00800 playitem=0 chapter=1 audio=2 pg=3 pg_on=0 ig=0 secaudio=0/0 menu=0 popup=0 still=0 uo=0x0 kit=0x0 tell_time=4.250s cur_title=1 eot=0 read_errors=0 broken_units=0
[   12.500] KEY ENTER -> 0
[   13.000] EVENT PLAYLIST 800 (0x320)
[   12.000] until PLAYLIST 800: HIT after 0.48s
[   12.000] until PLAYLIST 800: TIMEOUT after 8.00s
[   11.000] SHOT a1.ppm 1920x1080 nonblack=5120 bbox=10,20-300,90 (argb draws pg=0 ig=4 bg=0, yuv events=0)
[   11.000] PIC line 7 keyshot DOWN -> shot a1: CHANGED hash=00000000000000aa nonblack=5120 changed_area=10,20-300,90 (291x71, 800 px) since [line 5 key DOWN 1/1 +400ms]
[    9.000] REG PSR1 audio stream 2 (raw 0x00000002) by=disc-java CHANGED; was audio stream 1
[    9.100] REG PSR2 subtitle stream 3 display off (raw 0x00000003) by=disc-java CHANGED; was unknown
```

The effect, in this order (the first that applies ends it):

1. No `STATE(script)` line: `no final state`. Otherwise `s` is the last one.
2. `s.playlist` is `-0001`: `playlist not started`.
3. `s.broken_units > 0`: `clips not virtual`.
4. `s.tell_time < 1.0`: `media clock not running`.
5. The last `until PLAYLIST n` at or before `s` timed out, `n` as five digits is not `s.playlist`, and between the
   last key press at or before that wait and `s` no `EVENT PLAYLIST` names a playlist other than the one current
   before that key: `the awaited playlist did not start and no other did`.
6. `s.audio < 0`: `audio state unknown`. `pg_on` neither 0 nor 1: `subtitle state unknown`.
7. The last `REG PSR1` line, when there is one, does not give `s.audio` (none counts as 255), or the last `REG PSR2`
   line does not give `s.pg_on` and, when shown, `s.pg` (none counts as 4095): `registers disagree`.
8. Otherwise the effect: the playlist as printed, audio (255 is none), subtitle (4095 is none), shown.

- [ ] **Step 1: Write the failing tests** in `log.rs`'s `tests` module, each on a made-up log of a few lines:

```rust
#[test]
fn the_last_script_state_is_the_effect() {
    let log = parse(MADE_UP.as_bytes());   // the nine lines above, the STATE line last
    assert_eq!(
        effect_of(&log),
        Ok(Effect { playlist: "00800".into(), audio: Some(2), subtitle: Some(3), subtitle_shown: false })
    );
}

#[test]
fn each_reason_has_its_log() {
    for (log, reason) in [
        ("[ 1.000] KEY ENTER -> 0\n", "no final state"),
        (STATE_PLAYLIST_NONE, "playlist not started"),
        (STATE_BROKEN_UNITS_2, "clips not virtual"),
        (STATE_TELL_0_999, "media clock not running"),
        (AWAITED_800_TIMED_OUT_STATE_ON_00001, "the awaited playlist did not start and no other did"),
        (STATE_AUDIO_MINUS_1, "audio state unknown"),
        (STATE_PG_ON_2, "subtitle state unknown"),
        (PSR1_SAYS_3_STATE_SAYS_2, "registers disagree"),
    ] {
        assert_eq!(effect_of(&parse(log.as_bytes())), Err(reason), "{reason}");
    }
}
```

  and by name: `audio_255_and_subtitle_4095_are_none`; `a_clock_of_exactly_one_second_runs`;
  `a_timed_out_wait_is_forgiven_when_another_playlist_started_after_the_key`;
  `a_hidden_subtitle_does_not_compare_its_stream_with_the_register`; `a_state_of_another_kind_is_not_the_final_one`
  (`STATE(end)` and `STATE(PLAYLIST)` after the last `STATE(script)`); `bytes_that_are_not_utf8_do_not_stop_the_parse`;
  `a_carriage_return_at_a_lines_end_is_dropped`; `the_default_shot_is_the_last_before_the_last_enter`;
  `no_enter_means_no_default_shot`; `the_shots_own_picture_check_is_not_before_it`.
- [ ] **Step 2:** `CARGO test -p lazymkv-core --locked --offline menu::log` fails to compile (`parse` not found).
- [ ] **Step 3:** Implement the module. Compare `parse` line by line with the reference's `logparse.parse` and
  `labelimg._default_shot`, `_area_before`.
- [ ] **Step 4:** The same command passes; `CARGO test -p lazymkv-core --locked --offline menu::` passes with the 49
  shared cases.
- [ ] **Step 5:** Commit: `core: the menu session log and the effect of a session`.

### Task 2: The answer forms (`lazymkv-core`)

**Files:**
- Create: `crates/core/src/menu/answer.rs`, `docs/menu-agent/answer-format.md`
- Modify: `crates/core/src/menu/mod.rs`

**Interfaces:**
- Consumes: `core::menu::{Kind, Surface, Applies}`.
- Produces:

```rust
pub const ANSWER_FORM: &str = "lazymkv menu agent answer v1";
pub const ANSWER_MAX_BYTES: usize = 1_048_576;
pub const ANSWER_MAX_CHARS: usize = 200;
pub const ANSWER_MAX_ITEMS: usize = 400;

/// "<where>: <why>", in the reference's words; never holds a value from the answer.
pub struct BadAnswer(pub String);

pub struct ExplorerAnswer {
    pub start: StartClaim,
    pub play: Option<PlayClaim>,
    pub choices: Vec<ChoiceClaim>,
    pub not_mapped: Vec<String>,
    pub quirks: Vec<String>,
    pub blocker: String,
}
pub struct StartClaim { pub session: String, pub passed: Vec<String>, pub seconds_to_menu: Option<serde_json::Number> }
pub struct PlayClaim { pub label: String, pub session: String }
pub struct ChoiceClaim {
    pub section: String, pub label: String, pub kind: Kind, pub surface: Surface, pub applies: Applies,
    pub session: String, pub label_shot: String,
}
pub enum Highlights { One, None, Several }
pub enum Printed { Text, Icon, None }
pub struct CheckRow { pub id: String, pub highlights: Highlights, pub printed: Printed, pub heading: String, pub reading: String }
pub struct ReadingRow { pub id: String, pub printed: Printed, pub heading: String, pub reading: String }

pub fn parse_explorer(bytes: &[u8]) -> Result<ExplorerAnswer, BadAnswer>;
/// Both also refuse an id that comes twice.
pub fn parse_checker(bytes: &[u8]) -> Result<Vec<CheckRow>, BadAnswer>;
pub fn parse_reader(bytes: &[u8]) -> Result<Vec<ReadingRow>, BadAnswer>;
```

The forms: one JSON object whose keys are exactly the form's, at every level; `form` is `ANSWER_FORM`; `role` is
`explorer`, `checker` or `reader`. A session is `e` and three digits, an id is `play` or `c` and three digits, a
shot is one or two lower-case letters and one to three digits. Only `play` and `start.seconds_to_menu` may be null.
A note (`start.passed[]`, `not_mapped[]`, `quirks[]`, `blocker`) must be a string and is not refused for its
content: each control character becomes a space and it is cut to 200 characters. A refusal names the place as the
reference's `forms.py` does: `answer` for the object itself, then `start.session`, `choices[0].label`,
`checks[2].id`.

- [ ] **Step 1: Write the failing tests:**

```rust
#[test]
fn a_whole_explorer_answer_is_read() {
    let a = parse_explorer(EXPLORER_MADE_UP.as_bytes()).unwrap();   // two choices, a play, three notes
    assert_eq!(a.start.session, "e001");
    assert_eq!(a.choices[1].label_shot, "b2");
    assert_eq!(a.start.seconds_to_menu.as_ref().map(|n| n.to_string()), Some("12".into()));
}

#[test]
fn each_refusal_has_the_forms_sentence() {
    for (change, sentence) in [
        (Change::AddKey("answer", "extra"), "answer: keys differ (unknown: extra; missing: none)"),
        (Change::Set("choices[0].label", json!("x".repeat(201))), "choices[0].label: over 200 characters"),
        (Change::Set("choices[0].label", json!("a\u{7}b")), "choices[0].label: holds a control character"),
        (Change::Set("choices[0].session", json!("e01")), "choices[0].session: not a session name"),
        (Change::Set("choices[0].kind", json!("video")), "choices[0].kind: not one of audio, subtitle, version, bonus, other"),
        (Change::Set("start.seconds_to_menu", json!(true)), "start.seconds_to_menu: not a number or null"),
        (Change::Set("form", json!("v0")), "answer.form: not 'lazymkv menu agent answer v1'"),
    ] {
        assert_eq!(parse_explorer(&changed(EXPLORER_MADE_UP, change)).unwrap_err().0, sentence);
    }
}
```

  and by name: `a_file_over_the_limit_is_refused_before_it_is_parsed`; `nan_and_infinity_are_not_json`;
  `a_list_of_401_items_is_refused`; `a_note_keeps_200_characters_and_loses_its_control_characters`;
  `a_note_that_is_not_a_string_is_refused`; `the_checker_form_reads_its_five_fields`;
  `a_checker_id_that_comes_twice_is_a_bad_answer`; `the_reader_form_has_no_highlights`;
  `a_role_that_is_not_the_forms_is_refused`; `no_refusal_quotes_the_answers_text`.
- [ ] **Step 2:** `CARGO test -p lazymkv-core --locked --offline menu::answer` fails to compile.
- [ ] **Step 3:** Implement. The `where` paths and every sentence are compared with `forms.py`'s.
- [ ] **Step 4:** The command passes.
- [ ] **Step 5:** Write `docs/menu-agent/answer-format.md`: the three forms field by field with one made-up example
  each, the limits, the name patterns, what is refused and what is only tidied. Commit: `core: the three answer
  forms of agent mode`.

### Task 3: The text and the written form (`lazymkv-core`)

**Files:**
- Create: `crates/core/src/menu/text.rs`, `crates/core/src/menu/write.rs`
- Modify: `crates/core/src/menu/mod.rs`, `docs/menu-maps/format.md`

**Interfaces:**
- Consumes: `core::menu::{validate, FORMAT, FIXTURE}`, `core::menu::role::{role_text, audio_roles_in}`.
- Produces:

```rust
// text.rs
/// MB-11.
pub fn normalise(s: &str) -> String;
pub fn agree(a: &str, b: &str) -> bool;
/// White space runs made one space, trimmed.
pub fn collapsed(s: &str) -> String;
/// A choice's identity while merging: (section, label), each collapsed and case-folded.
pub fn choice_key(section: &str, label: &str) -> (String, String);
/// None when `s` can be stored as a label; else the reference's reason word.
pub fn label_problem(s: &str) -> Option<&'static str>;
/// MB-17: Python 3's `repr` of a string.
pub fn py_repr(s: &str) -> String;
/// A JSON string of `s`, never escaped beyond what JSON demands.
pub fn json_string(s: &str) -> String;

// write.rs
/// The file's text: known keys in the format's order, unknown keys after them, indent 1, never escaped beyond
/// what JSON demands, one trailing newline.
pub fn to_text(map: &serde_json::Value) -> String;
/// An empty map that passes `validate`.
pub fn new_map(slug: &str, disc_id_sha1: Option<&str>, listing_sig: Option<&str>, format: Option<&str>,
               made: serde_json::Value) -> serde_json::Value;
/// Appends `text` to a check's note after "; " unless it is already a part; a "; " inside `text` is written ", ".
pub fn add_note(check: &mut serde_json::Value, text: &str);
pub fn drop_notes(check: &mut serde_json::Value, texts: &[&str]);
```

- [ ] **Step 1: Write the failing tests:**

```rust
#[test]
fn the_fixture_is_written_back_byte_for_byte() {
    let map: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
    assert_eq!(to_text(&map), FIXTURE);
}

#[test]
fn a_whole_number_stays_whole_and_keys_take_the_formats_order() {
    let mut map = new_map("made-up-2", None, None, None, json!({"date": "2026-12-10", "by": "agent-explorer"}));
    map["start"]["seconds_to_menu"] = json!(12);
    map["zz_unknown"] = json!(1);
    let text = to_text(&map);
    assert!(text.contains("\"seconds_to_menu\": 12\n"), "{text}");
    assert!(text.find("\"by\"").unwrap() < text.find("\"date\"").unwrap());
    assert!(text.trim_end().ends_with("\"zz_unknown\": 1\n}"), "{text}");
    assert_eq!(validate(&map), Vec::<String>::new());
}

#[test]
fn two_readings_agree_by_the_rule() {
    assert!(agree("Audio  Commentary", "audio commentary"));
    assert!(agree("Cafe\u{301}", "CAFÉ"));
    assert!(agree("STRASSE", "straße"));
    assert!(!agree("", ""));
    assert!(!agree("Commentary 1", "Commentary 2"));
}
```

  and by name: `a_letter_outside_ascii_is_written_as_itself`; `an_empty_list_and_an_empty_object_stay_on_one_line`;
  `a_note_is_added_once_and_its_semicolon_becomes_a_comma`; `dropping_a_note_leaves_the_others`;
  `the_choice_key_ignores_case_and_spacing`; `a_label_with_a_line_separator_has_a_problem`;
  `py_repr_picks_the_quote_as_python_does` (`it's` gives `"it's"`, `say "a"` gives `'say "a"'`, both quotes give
  single quotes with `\'`); `py_repr_escapes_what_python_does_not_print` (a tab, U+0085, U+200B, U+2028, a
  private-use character; `é` and a CJK letter stay as they are).
- [ ] **Step 2:** `CARGO test -p lazymkv-core --locked --offline menu::write menu::text` fails to compile.
- [ ] **Step 3:** Implement. `to_text` is `serde_json`'s pretty writer with an indent of one space over the arranged
  value; the arranging follows the reference's `_ORDER`, `_NESTED` and choice, effect and check key lists.
- [ ] **Step 4:** Both commands pass.
- [ ] **Step 5:** In `docs/menu-maps/format.md`: the writer is "the spike's `menumap` or lazymkv's builder
  (`core::menu::write`)"; the sentence on `differs_from_play` says what both writers do for a choice without an
  effect (read it off `merge_result.py`'s new-choice path; Task 9 confirms it on the stored maps). Commit: `core:
  the menu map's written form and the comparison of two readings`.

### Task 4: Untrusted reads and pictures (`lazymkv-platform`, `lazymkv-tools`)

**Files:**
- Create: `crates/platform/src/plain.rs`, `crates/tools/src/menu_build/mod.rs`,
  `crates/tools/src/menu_build/picture.rs`
- Modify: `crates/platform/src/lib.rs`, `crates/tools/src/lib.rs`, `crates/tools/Cargo.toml` (`png = { workspace =
  true }`), `Cargo.lock`

**Interfaces:**
- Consumes: `core::menu::log::{SessionLog, default_shot, area_before}`.
- Produces:

```rust
// lazymkv_platform
/// The bytes of a plain file that has exactly one link, is not reached through a link or a reparse point as its
/// last part, and is at most `max` bytes. Anything else is an error; nothing is followed.
pub fn read_plain(path: &Path, max: u64) -> io::Result<Vec<u8>>;

// lazymkv_tools::menu_build::picture
pub const PICTURE_MAX_BYTES: u64 = 64 * 1024 * 1024;
pub const PICTURE_MAX_SIDE: u32 = 4096;
pub struct Picture { pub width: u32, pub height: u32, pub rgb: Vec<u8> }
/// None for anything that is not a readable 8-bit RGB or RGBA PNG within the limits.
pub fn read_png(path: &Path) -> Option<Picture>;
/// Writes a new file; an existing file is an error and is left alone.
pub fn write_png_new(path: &Path, picture: &Picture) -> io::Result<()>;
/// The label's picture as the reference's `make_label_image` makes it; Ok(false) when there is none.
pub fn label_image(session: &Path, log: &SessionLog, out: &Path, shot: Option<&str>, whole: bool) -> io::Result<bool>;
```

The picture rule: the shot is the given one or the log's default; a name that is not letters, digits, `_`, `.`, `-`
after a first letter or digit, or that holds `..`, gives none. Unless `whole`, the full-size `<shot>.png` is cut to
the last changed area before the shot, widened by 40 pixels and kept inside the frame; a cut with under half a
percent of its pixels lit (a channel of 32 or more) is dropped. Without a cut the picture is the whole
`<shot>_half.png`, refused when under half a percent is lit, or with `whole` only when no pixel is.

- [ ] **Step 1: Write the failing tests** (pictures are made in the test, a few pixels a side):

```rust
#[test]
fn a_second_link_makes_a_file_unreadable() {
    let dir = temp_dir("plain-link");            // each crate's own `testutil::temp_dir`
    let file = dir.join("log.txt");
    std::fs::write(&file, b"x").unwrap();
    assert_eq!(read_plain(&file, 10).unwrap(), b"x");
    std::fs::hard_link(&file, dir.join("other")).unwrap();
    assert!(read_plain(&file, 10).is_err());
}

#[test]
fn the_label_is_cut_to_the_changed_area_with_its_margin() {
    // an 200 x 120 frame, lit only in 100,50-119,59; the log's last change before shot a1 is that area
    let made = label_image(&session, &log, &out, Some("a1"), false).unwrap();
    let cut = read_png(&out).unwrap();
    assert!(made);
    assert_eq!((cut.width, cut.height), (100, 90));   // columns 60 to 159, rows 10 to 99: the area's ends count
}
```

  and by name: `a_link_as_the_last_part_is_not_followed` (skipped with a printed reason where links cannot be
  made); `a_folder_is_not_a_plain_file`; `one_byte_over_the_limit_is_refused`; `a_picture_wider_than_4096_is_none`;
  `a_png_of_16_bits_is_none`; `an_rgba_picture_loses_its_alpha`; `a_black_cut_falls_back_to_the_half_frame`;
  `whole_takes_the_half_frame_and_refuses_only_an_unlit_one`; `a_shot_name_with_two_dots_gives_no_picture`;
  `an_existing_picture_is_not_replaced`; `a_written_picture_reads_back_pixel_for_pixel`.
- [ ] **Step 2:** `CARGO test -p lazymkv-platform -p lazymkv-tools --offline plain picture` fails to compile.
- [ ] **Step 3:** Add the dependency and build once without `--locked`; `git diff Cargo.lock` must show one added
  line, `"png",` under `lazymkv-tools`, and nothing else (S2 otherwise). Implement `read_plain` for Unix and for
  Windows (link count and reparse flag read from the opened handle), then the pictures.
- [ ] **Step 4:** `CARGO test -p lazymkv-platform -p lazymkv-tools --locked --offline` passes.
- [ ] **Step 5:** Commit: `tools: untrusted file reads and the picture of a label`.

### Task 5: The explorer merge (`lazymkv-core`, `lazymkv-tools`)

**Files:**
- Create: `crates/core/src/menu/merge.rs`, `crates/tools/src/menu_build/explore.rs`
- Modify: `crates/core/src/menu/mod.rs`, `crates/tools/src/menu_build/mod.rs`,
  `crates/core/src/testsupport/mod.rs` (a made-up log's text for a given effect)

**Interfaces:**
- Consumes: Tasks 1 to 4.
- Produces:

```rust
// lazymkv_tools::menu_build
pub const SCRIPT_MAX_BYTES: u64 = 1_048_576;
pub const LOG_MAX_BYTES: u64 = 64 * 1024 * 1024;
/// One sentence in fixed words, with ids and counts only.
pub struct BuildError(pub String);

/// Makes `map_dir` (it must not exist) holding an empty valid map.
pub fn create_map(map_dir: &Path, slug: &str, disc_id_sha1: Option<&str>, listing_sig: Option<&str>,
                  made: serde_json::Value) -> Result<(), BuildError>;
pub fn load_map(map_dir: &Path) -> Result<serde_json::Value, BuildError>;

pub struct ExploreReport { pub choices_found: usize, pub claims_dropped: usize, pub play_label_filled: bool }
/// `sessions` holds one folder for each start of a role; this explorer's sessions are `sessions/<folder>/eNNN`.
pub fn merge_explorer(map_dir: &Path, answer: &ExplorerAnswer, sessions: &Path, folder: &str)
    -> Result<ExploreReport, BuildError>;

// lazymkv_core::testsupport
pub fn menu_log_text(playlist: &str, audio: i64, pg: i64, pg_on: bool, tell_time: f64) -> String;
```

The rules, in the reference's order (`runner._drop_refused`, then `merge_result`'s explorer path):

- **E0, dropped before the merge and counted.** The start, when its session's `script.txt` cannot be read. Play, when
  its session is not `e` and three digits in this folder, its script cannot be read, or its label has a problem; a
  label of exactly the empty string becomes `[no text]` instead. A choice whose section holds a control, surrogate,
  line or paragraph separator character, or whose session is outside. A choice with a new key whose label has a
  problem or whose script cannot be read. A choice with a known key, only when it would fill a missing effect and
  its script cannot be read.
- **E1.** The start is filled only while the map's start script is null; its script is stored as
  `scripts/start.txt`.
- **E2.** Play, when the map's Play has no effect yet, becomes the label, `scripts/play.txt`, the session's effect or
  null, and a check at `read` with the reason as its note. When Play already has an effect, a claim with another
  effect only adds a quirk.
- **E3.** A new key becomes a choice: id `c` and the next free three digits, the script as `scripts/<id>.txt`, the
  label's picture (the cut of Task 4 at the claim's shot) or null, the effect or null with the reason as note, level
  `read`.
- **E4.** A known key fills a missing effect (with its script, its picture and the note `effect from session …`), or
  adds a quirk when its effect differs or is missing, or fills a missing picture when its effect is equal.
- **E5.** `differs_from_play` is recomputed wherever both effects are objects.
- **E6.** `not_mapped` and `quirks` are appended; a blocker becomes a quirk.
- **E7.** The whole map is validated before anything is written; scripts and pictures are staged and reach the
  folder only with the map (MB-14).

- [ ] **Step 1: Write the failing tests** on a scratch sessions folder built from `menu_log_text` and made-up
  scripts:

```rust
#[test]
fn two_claims_become_two_choices_at_read() {
    let kit = Kit::new().session("e001", START).session("e002", play_log("00800", 1)).session("e003", play_log("00800", 2));
    let answer = kit.explorer(&[claim("Audio", "Made-up track one", "e002"), claim("Audio", "Made-up track two", "e003")]);
    let report = merge_explorer(&kit.map_dir, &answer, &kit.sessions, "explorer-1").unwrap();
    let map = load_map(&kit.map_dir).unwrap();
    assert_eq!(report.choices_found, 2);
    assert_eq!(map["choices"][1]["id"], "c002");
    assert_eq!(map["choices"][1]["script"], "scripts/c002.txt");
    assert_eq!(map["choices"][1]["check"]["level"], "read");
    assert_eq!(map["choices"][1]["effect"]["audio"], 2);
    assert_eq!(std::fs::read(kit.map_dir.join("scripts/c002.txt")).unwrap(), kit.script("e003"));
    assert_eq!(validate(&map), Vec::<String>::new());
}

#[test]
fn a_refused_merge_leaves_the_folder_as_it_was() {
    let kit = merged_once();
    let before = kit.snapshot();                         // every file's bytes under map_dir
    let answer = kit.explorer(&[claim_that_makes_the_map_invalid()]);
    assert!(merge_explorer(&kit.map_dir, &answer, &kit.sessions, "explorer-2").is_err());
    assert_eq!(kit.snapshot(), before);
}
```

  and by name: `a_claim_without_an_effect_is_a_choice_with_a_note_and_no_effect`;
  `a_session_whose_log_is_a_link_gives_no_effect` (Review Focus 1); `a_session_outside_the_folder_drops_the_claim`
  (Review Focus 3); `an_unreadable_script_drops_a_new_claim_and_counts_it`; `an_empty_play_label_is_stored_as_no_text`;
  `a_second_claim_of_a_key_fills_the_missing_effect`; `a_second_claim_with_another_effect_is_a_quirk`;
  `play_with_an_effect_is_not_overwritten`; `the_next_id_follows_the_highest`; `a_blocker_becomes_a_quirk`;
  `differs_from_play_follows_the_two_effects`; `a_map_folder_that_exists_is_not_made_again`.
- [ ] **Step 2:** `CARGO test -p lazymkv-tools --locked --offline menu_build::explore` fails to compile.
- [ ] **Step 3:** Implement: the decisions on values in `core::menu::merge`, the files in `explore.rs`. Every note
  and quirk text is the reference's.
- [ ] **Step 4:** `CARGO test -p lazymkv-core -p lazymkv-tools --locked --offline` passes.
- [ ] **Step 5:** Commit: `tools: the explorer merge of a menu map`.

### Task 6: The blind check (`lazymkv-core`, `lazymkv-tools`)

**Files:**
- Create: `crates/tools/src/menu_build/confirm.rs`
- Modify: `crates/core/src/menu/merge.rs`, `crates/tools/src/menu_build/mod.rs`

**Interfaces:**
- Consumes: Tasks 1 to 5; `core::menu::role::{AudioRole, role_text, audio_roles_in}`.
- Produces:

```rust
// lazymkv_core::menu::merge
/// 8.4: what is confirmed. `ids` is "play" (when Play has a script and an effect) and then, in map order, every
/// audio choice whose audio number is one of `numbers`; `numbers` are the audio numbers of audio choices whose
/// role text holds a commentary or audio description word; `unplaced` are such choices without an audio number.
pub struct Selection { pub ids: Vec<String>, pub numbers: Vec<i64>, pub unplaced: Vec<String> }
pub fn relevant(map: &serde_json::Value) -> Selection;
/// The lines text recognition read from one frame: plain, and inverted when it was read.
pub struct GuardLines { pub luma: Vec<String>, pub inverted: Option<Vec<String>> }
/// The roles of the first of the two readings that holds any (commentary, audio description).
pub fn guard_roles(lines: &GuardLines) -> Vec<AudioRole>;

// lazymkv_tools::menu_build
pub struct CheckEntry { pub id: String, pub script: PathBuf, pub label_shot: Option<String> }
/// What the checker is to run: the selection's ids without "play" whose script is in the map folder.
pub fn check_entries(map_dir: &Path, answer: &ExplorerAnswer, ids: &[String]) -> Result<Vec<CheckEntry>, BuildError>;
/// One id's check: the session that ran it (relative to the sessions folder) and, but for Play, the checker's row.
pub struct Checked { pub session: String, pub row: Option<CheckRow>, pub label_shot: Option<String> }
pub type Checks = BTreeMap<String, Checked>;          // an id that is missing was not checked
pub fn disputed(map_dir: &Path, checks: &Checks) -> Result<Vec<String>, BuildError>;
pub fn needs_guard(map_dir: &Path, checks: &Checks, thirds: &BTreeMap<String, ReadingRow>) -> Result<Vec<String>, BuildError>;
pub struct ConfirmReport {
    pub checked: Vec<String>,
    pub kept: BTreeMap<String, &'static str>,     // id -> the reference's kind word
    pub relabelled: Vec<String>,
    pub split: Vec<String>,
}
pub fn confirm(map_dir: &Path, sessions: &Path, checks: &Checks, thirds: &BTreeMap<String, ReadingRow>,
               guard: &BTreeMap<String, Vec<AudioRole>>) -> Result<ConfirmReport, BuildError>;
```

The rules for one entry at `read`, in order; the first that fails adds the reference's note and keeps the entry
(entries above `read` are left alone):

- **C1.** The check session's `script.txt` equals the map's script byte for byte.
- **C2.** The check session has an effect and it equals the map's.
- **C3** (not Play). A label picture can be made from the check session at the explorer's shot, as the whole half
  frame.
- **C4** (not Play). The checker saw one highlight, and printed text.
- **C5** (not Play). The label settles: the checker's reading agrees with the label; or the split (the reading is
  the one word `on`, the checker's heading agrees with the label, and a third reading says the same word under a
  heading that agrees with the label); or the third reading is printed text and agrees with the label; or it agrees
  with the checker's reading, which is a good label, and that reading becomes the label unless another choice
  already has or is getting that key (a clash).
- **C6** (not Play; only when a role comes from the heading). The checker's heading, or the third reading's unless
  split, agrees with the innermost heading of the section.
- **C7** (not Play; only when the settled role text holds a role). Every such role is among the guard's roles for
  this id.

On success: the picture is stored, a new label is written with the note `label was "…"`, the level becomes
`checked`, `label_reread` becomes `same` (the checker's reading for a split), earlier failure notes are taken out
and `checked blind` is added. `disputed` gives the ids that need a third reading; `needs_guard` those C7 applies to.

- [ ] **Step 1: Write the failing tests:**

```rust
#[test]
fn a_blind_check_that_holds_makes_the_choice_checked() {
    let kit = explored_with(&[("Audio", "Made-up commentary", 2)]).check_session("c001", SAME_SCRIPT, play_log("00800", 2));
    let checks = kit.checks(&[("c001", row(One, Text, "Audio", "made-up  COMMENTARY"))]);
    let guard = BTreeMap::from([("c001".to_string(), vec![AudioRole::Commentary])]);
    let report = confirm(&kit.map_dir, &kit.sessions, &checks, &BTreeMap::new(), &guard).unwrap();
    let map = load_map(&kit.map_dir).unwrap();
    assert_eq!(report.checked, ["c001"]);
    assert_eq!(map["choices"][0]["check"]["level"], "checked");
    assert_eq!(map["choices"][0]["check"]["label_reread"], "same");
    assert_eq!(map["choices"][0]["check"]["note"], "checked blind");
    assert_eq!(map["choices"][0]["label_image"], "img/c001.png");
}

#[test]
fn each_failing_condition_keeps_the_choice_at_read() {
    for (case, kind) in [
        (Case::AnotherScript, "another script"),
        (Case::NoEffect, "no effect"),
        (Case::AnotherEffect, "another effect"),
        (Case::UnlitFrame, "no label picture"),
        (Case::TwoHighlights, "not one highlight"),
        (Case::Icon, "no printed text"),
        (Case::ReadDifferentlyNoThird, "label read differently"),
        (Case::ThirdDiffersFromBoth, "third reading differs"),
        (Case::ThirdMakesAnotherChoicesLabel, "label clash"),
        (Case::HeadingReadDifferently, "heading read differently"),
        (Case::RoleWordNotRecognised, "role word not found"),
    ] {
        let (kit, report) = run_case(case);
        assert_eq!(report.kept.get("c001"), Some(&kind), "{kind}");
        assert_eq!(load_map(&kit.map_dir).unwrap()["choices"][0]["check"]["level"], "read", "{kind}");
    }
}
```

  and by name: `the_selection_is_play_and_every_choice_of_a_role_streams_number`;
  `a_role_choice_without_an_audio_number_is_unplaced`; `play_needs_only_its_script_and_its_effect`;
  `a_third_reading_that_agrees_with_the_checker_renames_the_choice`; `the_word_on_under_the_labels_heading_settles_as_the_label`;
  `the_split_needs_the_third_reading`; `the_guard_takes_the_inverted_lines_only_when_the_plain_ones_hold_no_role`;
  `a_choice_already_checked_is_left_alone`; `an_id_the_map_does_not_have_writes_nothing`;
  `a_check_session_outside_the_sessions_folder_writes_nothing`; `a_failed_confirm_leaves_the_folder_as_it_was`;
  `only_a_differing_reading_with_one_highlight_and_text_is_disputed`.
- [ ] **Step 2:** `CARGO test -p lazymkv-tools --locked --offline menu_build::confirm` fails to compile.
- [ ] **Step 3:** Implement from the reference's `roletext.py`, `confirm.py` and `guard.py`.
- [ ] **Step 4:** `CARGO test -p lazymkv-core -p lazymkv-tools --locked --offline` passes.
- [ ] **Step 5:** Commit: `tools: the blind check of a menu map`.

### Task 7: The replays (`lazymkv-tools`)

**Files:**
- Create: `crates/tools/src/menu_build/replays.rs`
- Modify: `crates/tools/src/menu_build/mod.rs`

**Interfaces:**
- Consumes: Tasks 1, 3, 5; `core::menu::REPLAYS_NEEDED`.
- Produces:

```rust
/// One replay of an entry: its session folder (relative to the sessions folder) and the exit code it ended with.
pub struct ReplayRun { pub session: String, pub exit: i32 }
pub struct ReplayReport { pub replayed: Vec<String>, pub failed: Vec<String>, pub agreed: Vec<String>, pub filled: Vec<String> }
pub fn apply_replays(map_dir: &Path, sessions: &Path, runs: &BTreeMap<String, Vec<ReplayRun>>)
    -> Result<ReplayReport, BuildError>;
```

The rules, for each given entry in map order with Play first: a run without an effect, or with an exit code other
than 0, fails the entry, its reason goes into the note, and an entry at `replayed` goes back to `checked` with
`replays_equal` false; runs that do not all equal the first: the note `replays differ`, the same way back; an entry
without an effect takes the runs' effect and `differs_from_play` is computed again; runs that are equal but not the
map's effect: the note `replays give ` and the runs' effect as playlist/audio/subtitle/on-or-off (`none` for no
stream), the same way back; fewer than 3 runs change no level; otherwise an
entry at `checked` becomes `replayed` with `replays` the number of runs and `replays_equal` true. The map is saved
once.

- [ ] **Step 1: Write the failing tests:** `three_equal_runs_make_a_checked_choice_replayed` (asserting `level`,
  `replays` 3, `replays_equal` true and an empty `validate`); `two_runs_change_no_level`;
  `a_run_that_differs_from_the_others_is_noted_and_promotes_nothing`; `equal_runs_that_differ_from_the_map_are_noted`;
  `a_run_that_ended_with_exit_1_fails_the_entry`; `a_replayed_entry_that_fails_goes_back_to_checked`;
  `an_entry_at_read_is_not_promoted`; `play_is_replayed_like_a_choice`; `an_unknown_id_writes_nothing`.
- [ ] **Step 2:** `CARGO test -p lazymkv-tools --locked --offline menu_build::replays` fails to compile.
- [ ] **Step 3:** Implement from the reference's `replay._apply` and `_recompute_differs`.
- [ ] **Step 4:** `CARGO test -p lazymkv-tools --locked --offline` passes.
- [ ] **Step 5:** Commit: `tools: what three replays do to a menu map`.

### Task 8: The developer verb and the notes' first half (`lazymkv-dev`)

**Files:**
- Modify: `crates/dev/src/cmd/menu.rs`, `crates/dev/src/lib.rs` (the `menu` row's synopsis, which today names two
  of its five verbs), `crates/tools/src/menu_build/mod.rs`
- Create: `docs/menu-agent/step-4-map-builder.md`

**Interfaces:**
- Consumes: Tasks 2 to 7.
- Produces: `lazymkv-dev menu build INPUTS --out DIR`, and in `lazymkv_tools::menu_build`:

```rust
/// The inputs file below, read whole; a problem is one sentence that quotes nothing from the file.
pub struct BuildInputs { /* the file's keys */ }
pub fn read_inputs(path: &Path) -> Result<BuildInputs, BuildError>;
/// `stage` is the last stage that ran; `reason` is set when there was nothing to confirm; `lines` are the
/// printed lines but the last.
pub struct BuildOutcome { pub stage: &'static str, pub reason: Option<&'static str>, pub lines: Vec<String> }
/// Runs every stage the inputs hold, in the order explore, select, check, guard, confirm, replay.
pub fn build_all(inputs: &BuildInputs, out: &Path) -> Result<BuildOutcome, BuildError>;
```

The inputs file (form `lazymkv menu build inputs v1`, at most 1 MiB, unknown keys refused; relative session names
are below `sessions`):

```json
{
 "form": "lazymkv menu build inputs v1",
 "slug": "made-up-1", "disc_id_sha1": null, "listing_sig": null,
 "made": {"by": "agent-explorer", "checked_by": "agent-checker", "date": "2026-12-10"},
 "sessions": "/abs/sessions",
 "explorer": {"folder": "explorer-1", "answer": "/abs/explorer-1/work/answer.json"},
 "checker": {"answer": "/abs/checker-1/work/answer.json",
             "sessions": {"play": "play/v-play-1", "c001": "checker-1/v-c001-1"}},
 "reader": {"answer": "/abs/reader-1/work/answer.json"},
 "guard": {"c001": {"luma": ["made-up line"], "inverted": null}},
 "replays": {"play": [{"session": "replay-play-20261210-120000-1", "exit": 0}]}
}
```

`checker`, `reader`, `guard` and `replays` may be null or absent; the build then ends after the last stage it has
inputs for. What it prints, one line a stage, then one last line:

```text
explore choices=2 dropped=0
select ids=2 streams=1
confirm checked=2 kept=0 relabelled=0 split=0
replay replayed=2 failed=0
BUILD ok level=replayed choices=2
```

`BUILD ok` also ends a build that has nothing to confirm (`BUILD ok level=read choices=2 reason=no role choice`, or
`reason=play has no effect`). `BUILD failed at STAGE: REASON` with exit code 1 for a bad answer or a refused merge.
Exit code 2 for a usage error, unreadable inputs or an existing `DIR`.

- [ ] **Step 1: Write the failing tests** in `menu.rs`'s tests with `testutil::call`:
  `build_runs_every_stage_and_prints_counts` (the five lines above, exit 0, and `menu show` reads the result);
  `build_without_a_checker_stops_after_select`; `a_bad_explorer_answer_fails_at_explore_with_exit_1_and_makes_no_folder`;
  `an_existing_out_folder_is_a_usage_error`; `an_unknown_key_in_the_inputs_is_refused`;
  `no_line_of_output_holds_a_label_or_a_recognised_line` (the made-up label, reading and guard line are searched
  for in stdout and stderr); `a_stream_with_one_choice_left_at_read_gets_no_role` (the built map through
  `decide --menu`'s reader: `audio_roles` gives that stream no confirmed role); `the_help_lists_build`.
- [ ] **Step 2:** `CARGO test -p lazymkv-dev --locked --offline menu` fails (unknown verb `build`).
- [ ] **Step 3:** Implement `BuildInputs`' reading, `build_all`, the verb and its help.
- [ ] **Step 4:** The workspace run of Global Constraints passes; record the counts.
- [ ] **Step 5:** Write the notes' first half in step 3's form: what this pull request delivers, how it looks (the
  verb, the inputs, the printed lines), the owner's answers, the rulings MB-1 to MB-17, the rules E0 to E7, C1 to C7
  and the replays as built, known limits. Commit: `dev: menu build makes a map from stored answers and sessions`.

### Task 9: The proof on the stored runs (the controller, private)

Everything here reads `~/lazymkv-menu-spike/out/agent-mode-trial/` and writes only under
`~/lazymkv-menu-spike/out/agent-mode-builder/`. Discs are `d01` to `d18` in its output; nothing of it is committed.

- [ ] **Step 1:** A private script that, for one run of one disc, writes the inputs file from the stored layout (the
  accepted start of each role, the last check session of each id from the checker's state, the guard's recognised
  lines, the replay sessions in their order, the stored map's `made` and disc block) and, after the build, compares:
  `menu-map.json` by bytes, every file under `scripts/` by bytes, every picture under `img/` by size and pixels,
  and that neither folder holds a file the other lacks.
- [ ] **Step 2: One disc first.** Build `lazymkv-dev` (`CARGO build -p lazymkv-dev --locked --offline`), run the
  trial's first disc, read the comparison. Fix what differs before any other disc is run.
- [ ] **Step 3: The 18.** All of the second run. Each difference is reduced to a made-up case that shows it (no text
  of a disc) and goes back to the implementer of the task that owns the rule, with a test; then all 18 are built
  again. S1 when a difference is not the new code's.
- [ ] **Step 4: The 4 tries** (MB-16).
- [ ] **Step 5:** Record in the ledger and the notes, as counts only: maps equal of 18 and of 4, scripts and
  pictures compared, the entries at each level, each fault found on the way with the commit that fixed it, and what
  the stored maps show for `differs_from_play` (Task 3's sentence).

The proof passes when all 18 maps, their scripts and their pictures are equal.

### Task 10: The whole-branch review, the notes, the stop (the controller)

- [ ] **Step 1:** The whole-branch review on opus, split by area: the rules in `core::menu`; the file work in
  `menu_build` and `read_plain`; the verb and the documents. One fix wave, one scoped re-review.
- [ ] **Step 2:** The notes' second half: what was measured (Task 9's counts), task by task, the documents changed,
  deferred minor findings, the review, the tests table; the execution rulings as MB-E1 onward, each with its cost.
- [ ] **Step 3:** The private-name scan of the branch's added lines and the repository's own name check; the
  workspace run once more on the head.
- [ ] **Step 4: The stop.** The owner gets the result, the list of every ruling with its cost, and the question
  about the push and the pull request.

---

## What pull request 2 holds (its own plan, after this one's stop)

- **The session tool:** one session through the launcher: the path rules, the check of the runtime's hashes, the
  time cap, the launcher's last line, the driver's pictures made into PNG and half-size PNG, the log lines passed
  on. It talks to the launcher only through its command line and its last line, so that step 5's Rust launcher can
  take the C launcher's place.
- **The agent's command:** `play`, `check` and `status`, bound to one job's sessions, with the session limit and the
  refusals of the design's 8.6.
- **The disc tree** made from a job folder: `nav\`, `menu-files\` and a sparse stand-in of the listed size for every
  clip.
- **The replayer** that runs what `apply_replays` reads.
- **The three briefs,** written anew, with the test that checks each names the command, the forms and the exit
  codes this code has.
- **Its proofs:** one disc on the Mac inside the existing sandbox; then the 13 key maps on the mini PC, 317 entries,
  whose effects must equal the Mac's. That needs the owner's yes, the Windows step's folder still on the mini PC,
  and a slot agreed with phase 3's acceptance.

## What no step holds yet

The design's five steps do not say where these go. They are named here so that they are not lost; none is this
plan's.

- **The driver and the launcher in the release.** The driver is C against libbluray and exists only on a local
  branch, built by hand on the Mac. Nothing in the repository builds it, pins its sources or carries its licences,
  and the main design says only MakeMKV is found rather than shipped and that Java is not shipped. The Windows
  step's own ruling puts the launcher's Rust version into step 5.
- **Text recognition on a menu frame:** a mode of the `lazymkv-ocr` worker (MB-8).
- **From the Windows step, still open:** disk space is not held by the launcher; the containment starts only in the
  logged-on desktop session; which Java versions are accepted.
