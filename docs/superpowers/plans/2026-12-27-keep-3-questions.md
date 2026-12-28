# What to Keep, 3 of 6: the Questions, the Settings and the Gate. Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** lazymkv asks what to keep, in plain words and without a push towards any answer, and starts no new disc before
the answers are there. From here on the whole can be tried with `lazymkvctl`.

**Architecture:** The settings gain one group, `keep` (`core::keep::Keep`), whose values are `null` until the user
answers. `Settings::answers()` makes the `Answers` of plans 1 and 2 from it. The texts are data; `lazymkvctl keep` draws
them now, the app later. Where a new job would be made, the engine asks whether a question is open and the set-up is
finished. A remembered file says who decided each entry.

**Tech Stack:** Rust (the workspace toolchain, `serde`), GitHub Actions (`ci.yml`).

**Spec:** `docs/superpowers/specs/2026-12-27-what-to-keep-design.md` ("the design"): parts 4, 6 to 8, 9.1, 9.7, 12 (pull
request 3), 13, 14. Beside it `docs/superpowers/specs/2026-10-04-lazymkv-design.md` ("the spec"), 5, 8.8, 11 to 14, and
`docs/superpowers/specs/2026-12-27-tray-app-design.md` ("the app's design"), 9.1, 9.2, 11 for `setup_done`.

**When:** after plans 1 and 2 (`2026-12-27-keep-1-..`, `-2-..`), and after the menu runtime's step 3, which goes first
in `owner.rs`. Phase 4b (`owner.rs`, `decision.rs`, `review_doc.rs`), PU-5's unreadable title (`route`) and the library
folders (`decision.rs`) touch the same files: whoever is second merges main first. The problem report's table of a job's
values gains `keep`, `setup_done`, `in_doubt`, `asked`, `named` and `by`. Line numbers are those of main `4b199eef`.

## Global Constraints

- Plan 1's Global Constraints hold here word for word and go into every subagent's task, but for models and ledger:
- Every subagent is given a `model`: sonnet for Task 4, opus for the others and for the reviews.
- Rulings made while building are KP3-E1 and so on, in `.superpowers/sdd/2026-12-27-keep-3/progress.md` (git-ignored).
- No steering (spec 13.1): no answer is chosen beforehand, marked, called usual or recommended, or set in another type.
  A question that is skipped stays open, and lazymkv never fills it in.
- A job folder, a remembered file and a settings file from before load, decide and are written as before.

## Questions for the owner ("yes, as recommended" takes both)

1. **The proof on your own recordings.** The design promises that your answers keep the same tracks as today's rules on
   every recorded title. CI does not have your recordings.
   - (a) **One build of the tool crate on the Mac** (*recommended*). It decides every recording twice, by today's rules
     and by your answers, and lists what differs.
   - (b) No such build: CI's made-up discs alone prove it.
2. **Discs ripped before this change.** What lazymkv remembers of them does not say which choices were yours. Whose are
   they once you change an answer? You once dropped a second English track by hand, say, and now you also want German.
   - (a) **lazymkv's** (*recommended*). Rip the disc again, and the German sound and subtitles are in the file. The
     English track you dropped comes back, or lazymkv asks about it again.
   - (b) Yours. The English track stays out. The German stays out too, since the old choice for it was "leave out". So
     does every commentary, also after you choose to keep them.

## This plan's rulings

| | Ruling, and what it costs if it is wrong |
|---|---|
| KP3-R1 | **One type, two meanings of a missing key.** `Settings.keep` is an Option. `None` is "made before this change" and gives `before_choices`: job folders and `lazymkv-dev --settings`. `Store::settings_file()` alone, also for an absent file, and `settings()` for an unreadable one pass theirs through `for_installation()`, which makes `None` a group with every question open. If wrong: a new disc runs on rules nobody chose. |
| KP3-R2 | **The two old keys become Options**, left out of the JSON when `None`; `before_choices` reads `None` as on. So an old job's documents keep them. `settings_set` refuses them by name, also in a whole file saved before this change. |
| KP3-R3 | **Only an answer that is there hides a question.** With `scope` open all others count as shown: a fresh installation has 18 open questions. An answer that makes a hidden question appear opens it, and the next disc waits. |
| KP3-R4 | **A question of a later version** (KO-4) carries `since` and `before`. It is open only when `asked` is empty or has reached `since`; else `answers()` takes `before`, and `unasked()` lists it. All of today's have `since: 1`. What is shown and told of one comes with the first of them, in plan 6. |
| KP3-R5 | **The texts are the design's, word for word, but where that would be untrue today.** They and every new text say "movie" (the app's design, TO-4), as the design's part 7 now does; the older texts of the sheet stay. Task 1 adds four refusals, Task 2 the sentences of `say_back`. The table below holds what differs. |
| KP3-R6 | **One notification for each insertion**, kept in memory with the drive: a changed setting is none, an engine that starts with the disc in tells it once more. Only the reason `answers` notifies; the older refusals now stand in the snapshot too. |
| KP3-R7 | **The snapshot is pushed again** to every client when `keep_open` or `discs_waiting` changes. |
| KP3-R8 | **A kept sound track with a `kind` is never stored as `keep`**, which there means programme sound (KP1-R4). One the user decided on is stored as `commentary` when it is one. Any other, and one that only the rules decided on, gets no entry: the same marks decide it again. If wrong: its title's confidence is 0.95, not 1.00, enough for filing. |
| KP3-R9 | **What the user decided at the sheet** is written at the approval, as `asked` and `named` in `review.json`: the new decision has no reasons any more. A word that confirms what stands is an answer, so every item the user named counts; Enter names nothing. An approval with either writes both files, also when nothing changes; one with neither writes neither, as today. A filed job whose answers change nothing is not filed again, as today, and records nothing. |
| KP3-R10 | **KC-9 is judged in `review_doc::check`.** A commentary alone is not sound, also when commentaries are kept, nor is any other kept track with a `kind`, unless the user answered `keep`. A title whose sheet lists no sound track at all is filed as today. |
| KP3-R11 | **A remembered file without marks** holds "keep" or "drop" for every track of a title, whoever decided. Read as the user's (KC-11), it would leave German subtitles, French sound and every commentary out of each second rip. So once one answer differs from today's rules, only what those rules cannot have written is the user's (the table in Task 6). The titles are planned again when `cuts` is not `every` and the list holds more than one version; the identity stays. The whole cost: gone are a user's "drop", versions picked by hand, a changed subtitle role, and a "keep" over TheDiscDB's description, the menu or a checksum or as the answer to `commentary_detected`. Each follows the new answers or is asked about again. This turns KC-11 round, so it is question 2. |
| KP3-R12 | **Phase 4b moves all texts to `crates/engine/src/words.rs`.** If that is on main first, the notification is its row for `waiting`, `answers`; if not, a function in `notify.rs` that the phase moves. |
| KP3-R13 | **Only what a reason is about was asked.** A point lists every track of its title. So `commentary_detected` asks about the suspected track, `subtitle_ambiguous` about the kept tracks in doubt, a titles point about its titles. `no_wanted_audio`, `original_language_missing`, `audio_reference_unclear` and `remembered_streams_differ` are about the title as a whole: there only what was named counts. The design's 9.1 reads wider. If wrong: a track the user saw there and left as it was follows a changed answer in the next rip. |
| KP3-R14 | **The user's "keep" in a file that is not read whole** counts without the place and the default that the rules wrote beside it. A user's entry says `default: true` only when the user's word was "default"; read whole that loses nothing, since the first track is the default anyway. If wrong: a track once kept by hand would play before a language chosen later. |
| KP3-R15 | **A job whose own `settings.json` does not read** gets the installation's settings when the engine starts, as today (`job_settings`, `owner.rs` 1189, called at 1834 alone), and so its answers. With a question open its Plan fails with `answers()`'s sentence; its Decide fails on the file itself, as today. If wrong: a damaged job is planned by answers it was not started with. |
| KP3-R16 | **`setup_done`** is a setting of its own, an Option for the reason of KP3-R1. `for_installation()` makes a missing one on when `staging_root` is set, else off. The engine asks it after the questions, and no notification is sent for it. `lazymkvctl settings set` sets it. If wrong: a PC set up without `staging_root` waits until somebody sets it by hand. |

| Text of the design's part 7 | Here (KP3-R5) | Why |
|---|---|---|
| `scope`, Everything | "You get every version of the movie that lazymkv finds, every sound track and all subtitles. Extras and the 3D picture are not kept yet." | Plan 6 changes it. |
| `scope`, detail | "up to 14 more questions" | `extras` and `picture_3d` have no text yet (`NOT_YET`). |
| `sound_tracks`, Every one | "You get them all and can switch between them in your player." | A copy can be left out. |
| `sound_for_blind`, `music_only`, Leave it out | "The file is without it. Where lazymkv is not sure what a track is, the track stays in." | No rule asks there (KC-5). |
| the own copy | "deleted 7 days after the movie is filed, or earlier when room is needed" | `room_for` (`owner.rs`) deletes a filed job's rip early (T35-R22). |
| the notification | "Answer its questions with lazymkvctl keep ask." | There is no app yet. |

## Where each part is built

| The design says | Task | The test that pins it |
|---|---|---|
| The group, hidden questions, refusals (6, 7) | 1 | `the_group_is_the_design_s_part_6`, `a_hidden_question_has_the_design_s_value`, `every_refusal_is_a_plain_sentence` |
| The texts, saying it back, a later question (7, 9.7, 13) | 2 | `no_text_holds_a_word_the_design_refuses`, `the_design_s_example_is_said_back`, `a_later_question_stops_nobody_who_had_answered_everything` |
| Old keys, old files, evidence off (6, KC-23); `setup_done` (the app's design, 11); the pinned documents (12) | 3, 4 | `an_old_job_folder_keeps_todays_rules_and_an_old_installation_is_asked`, the eight characterisation files |
| What the user decided at the sheet (9.1) | 5 | `only_what_a_reason_is_about_was_asked`, `an_approval_that_only_confirms_writes_both_files` |
| Marks in remembered files, files without (9.1, KC-11) | 6 | `a_changed_answer_leaves_only_the_user_s_own_entries`, `a_file_without_marks_is_the_user_s_only_where_the_old_rules_differ` |
| The sheet's words, KC-9, KC-25 | 7 | `the_word_commentary_says_whether_the_track_stays`, `a_title_with_sound_is_not_approved_without_any` |
| The gate, the snapshot, one notification, `lazymkvctl keep` (8) | 8, 9 | `a_disc_put_in_before_the_answers_waits_and_the_last_answer_starts_it`, `keep_ask_asks_says_back_and_saves_only_on_y` |
| The owner's answers decide as today's rules (13) | 1, 10 | `the_owner_s_answers_are_todays_rules`, Task 10's comparison |

## Review Focus

| | What happens | Expected | Task and test |
|---|---|---|---|
| 1 | A user answers for one language and later adds a second, so that "What plays first" opens. | The change is saved, the next disc waits, a running job goes on. | 8, `an_answer_that_opens_another_question_stops_the_next_disc_only` |
| 2 | The user dropped a track in review, then changes the answer on commentaries and puts the disc in again. | That track stays out, the commentary follows the new answer. | 6, `a_changed_answer_leaves_only_the_user_s_own_entries` |
| 3 | A disc ripped last month comes back after the user added German. | Its German sound and subtitles are in the new file. | 6, `an_old_file_keeps_no_new_language_out` |
| 4 | A settings file saved last month is sent back. | It is refused with the new keys' names, and nothing is written. | 8, `a_settings_file_from_before_is_refused_by_name` |
| 5 | The input ends or the engine goes away during `keep ask`. | Nothing is saved, and the user reads so. | 9, `an_input_that_ends_saves_nothing` |

### Task 0: Start (controller)
- [ ] **Step 1: The base.** The answers to the questions go into the ledger. `git fetch origin`, merge `origin/main`.
  Write to the ledger what moved in this plan's files since `4b199eef`, and whether `words.rs` exists (KP3-R12).
- [ ] **Step 2: The owner's installation**, read-only and on the owner's word: does its `settings.json` name
  `keep_tuning_evidence`? Only yes or no is written down. Without the word this waits for Task 10's last step.

### Task 1: The group as it is stored
- **Files:** Create `crates/core/src/keep/stored.rs`. Modify `crates/core/src/keep/mod.rs`, `crates/core/src/lang.rs`.
- **Consumes:** plan 1's `Key`, `Answers` and their types; `lang::{norm_lang, LANGUAGE_NAMES, language_name}`.
- **Produces:**
```rust
pub enum Scope { Everything, Choose }
/// One `pub` field for each `Key`, in its order, each an Option of its type (`commentaries: Option<KeepOrLeave>`), then
/// `pub asked: Option<u32>`. `#[serde(default, deny_unknown_fields)]`, `Default`; a value not answered is `null`.
pub struct Keep { .. }
impl Keep {
    pub fn shown(&self) -> Vec<Key>;             // answered or not, in the order of `Key` (KP3-R3)
    pub fn open(&self) -> Vec<Key>;
    pub fn answers(&self) -> Result<Answers, Vec<Key>>;
    pub fn problems(&self) -> Vec<String>;
    /// One answer from its stored value, a list with commas between ("own,deu"); None takes the answer back.
    pub fn set(&mut self, key: Key, value: Option<&str>) -> Result<(), String>;
    pub fn value(&self, key: Key) -> Option<String>;            // as `set` reads it
}
/// lang.rs: the three-letter code of a two- or three-letter code or of a name in `LANGUAGE_NAMES`, in any case.
pub fn find(text: &str) -> Option<String>;
/// keep/mod.rs, under any(test, feature = "testsupport"): the owner's rules, given as answers.
pub fn todays_answers() -> Keep;
```

`todays_answers`: choose; sound `[own, eng]`, every track, the six kinds left out; first `own`, `speakers`, `eng`;
subtitles `[eng]`, `both`, `foreign_parts` kept, the two other kinds left out; every version; `asked` 1. The answers'
types read and write the design's words. A code is read into its three-letter form (one that `find` does not know in
lower case, for `problems` to name), a language named twice once.

| `problems()`: when | The sentence |
|---|---|
| `sound_languages: []` | the design's: "With no language chosen, every movie would be without sound. ..." |
| `subtitle_languages: []` | "With no language chosen, no movie would have subtitles. Choose at least one language, every language on the disc, or no subtitles." |
| a shown `first_language` that is not kept | the design's: "German cannot play first, because sound in German is not kept." For `own`: "The movie's own language cannot play first, because sound in it is not kept." |
| a shown `first_subtitles` that is not kept | "Subtitles in German cannot show by themselves, because subtitles in German are not kept." For `own`: "Subtitles in the movie's own language cannot show by themselves, because they are not kept." |
| a code nobody knows, in any key | the design's: "\"xx\" is not a language lazymkv knows." |

- [ ] **Step 1: Write the failing tests** in `stored.rs`:

| Test | What it holds |
|---|---|
| `the_group_is_the_design_s_part_6` | The default writes twenty keys and `asked`, all `null`, in the design's order. Every value of part 6's table is read and written back. `"yes"` for `commentaries` and an unknown key are errors. `["de", "GER", "own"]` becomes `["deu", "own"]`. |
| `the_owner_s_answers_are_todays_rules` | `todays_answers().answers()` with `before_choices` set to true equals `Answers::before_choices(&Settings::default())`. |
| `a_hidden_question_has_the_design_s_value` | Each case of the design's list "What `Answers` holds where a question was not shown"; one language also as `["deu", "ger"]`. |
| `open_questions_are_those_shown_and_not_answered` | Nothing answered: 18, all but `extras` and `picture_3d`. `everything` alone: the three on what plays first. `todays_answers()`: none; without `cuts`: `Err(vec![Key::Cuts])`. |
| `going_back_to_choosing_finds_the_earlier_answers` | `todays_answers()`, everything, choose: nothing is open, every value is as it was. |
| `every_refusal_is_a_plain_sentence` | The table above, each sentence whole. A `first_language` that is hidden or empty raises nothing, nor does `[deu]` without the movie's own language (KC-10). |
| `set_reads_what_value_writes` | Every key and value. `set(SoundLanguages, "own,German")` gives `["own", "deu"]`. `"maybe"` for `commentaries` gives "commentaries is \"keep\" or \"leave_out\", not \"maybe\"". |

- [ ] **Step 2: Run**, expected FAIL to compile: `CARGO test -p lazymkv-core --locked --offline keep::`.
- [ ] **Step 3: Implement**, run it again, expected PASS, and commit `core: the answers as the settings store them`.

### Task 2: The questions, and the answers said back
- **Files:** Create `crates/core/src/keep/questions.rs` and `keep/say_back.rs`. Modify `keep/stored.rs`.
- **Consumes:** Task 1. **Produces:**
```rust
pub enum Page { First, Sound, RarerSound, Subtitles, PlaysFirst, RestOfDisc }           // in the order they are asked
impl Page { pub fn title(self) -> &'static str; pub fn lines(self, retention_days: u32) -> Vec<String>; }
pub enum Offer {
    Answer { value: &'static str, label: &'static str, gives: &'static str },
    AnyLanguage,                                 // any of `LANGUAGE_NAMES`
    KeptLanguages,                               // each one that is kept, any where every one is
}
/// A question's stable ID is `key.as_str()`, an answer's that and its stored `value`.
pub struct Question {
    pub key: Key, pub page: Page, pub text: &'static str, pub detail: Option<&'static str>, pub several: bool,
    pub offers: &'static [Offer], pub since: u32, pub before: Option<&'static str>,
}
pub fn questions() -> &'static [Question];       // by page, each page in the design's order
pub const INTRO: [&str; 2];
pub const NOT_YET: [Key; 2] = [Key::Extras, Key::Picture3d];
pub const SET: u32 = 1;
impl Keep { pub fn unasked(&self) -> Vec<Key>; }                                        // KP3-R4
pub fn say_back(answers: &Answers, retention_days: u32) -> Vec<String>;                 // one string for each paragraph
```

`lines` are the design's page lines, with "1 day" or "7 days" and KP3-R5's addition. `gives` is empty where the design
gives an answer no sentence. `say_back` builds the paragraphs below, each left out when it has no sentence.

| Paragraph | Sentences, in this order |
|---|---|
| Sound | "You get the sound in the movie's own language and in German, every track of them." ("in" before each, commas from three on; "in every language on the disc"; "every track of it" for one language; for `first` "one track for each language", for one language "one track".) With more than one language: "German plays first." or "The movie's own language plays first." Then "Of two tracks in one language, the one for more speakers plays first." or "... the one stored more exactly plays first." Then for each kind kept: "Tracks on which the makers talk over the movie are kept."; "Tracks on which a voice describes the picture for blind viewers are kept."; "Tracks with only music, or only music and effects, are kept."; "The sound of a small second picture is kept."; "Simpler copies are kept."; "Second copies of a track are kept." |
| Subtitles | `none`: "You get no subtitles." and no more. Else "You get subtitles in German." Right after it "They show by themselves when a movie plays in another language." when the one chosen language is the one that shows, else "The ones in German show ...", or "None show by themselves." Then "If a movie has ordinary ones and ones for the deaf and hard of hearing, you get both.", "... you get the ordinary ones." or "... you get the ones for the deaf and hard of hearing." Then "Subtitles for the parts in another language are kept."; "Subtitles that are no dialogue are kept."; "Further subtitles are kept." |
| Versions | "You get every version of a movie that lazymkv finds."; "If a movie has more than one version, you get the longest."; "... you get the cinema version." |
| Left out | "Left out of the file: " and, in this order, what is left out: "sound in other languages" (unless every language is kept), "the other tracks in the same language" (under `first`, in place of the two kinds of copies), "tracks on which the makers talk over the movie", "the voice that describes the picture for blind viewers", "tracks with only music", "the sound of a small second picture", "simpler copies", "second copies of a track"; then "all subtitles" under `none`, else "subtitles in other languages" (unless every language is kept), "the ordinary subtitles where a movie has ones for the deaf and hard of hearing" or "the subtitles for the deaf and hard of hearing where a movie has ordinary ones", "subtitles for the parts in another language", "subtitles that are no dialogue", "further subtitles". Then "They can be had again only from the disc, or from lazymkv's own copy, which is deleted 7 days after the movie is filed, or earlier when room is needed." ("It" for one thing in the singular alone) |
| Not copied | "Not copied at all: extras and the 3D picture. They can be had again only from the disc." With `longest` or `cinema` the list starts with "the other versions of a movie" |

- [ ] **Step 1: Write the failing tests:**

| Test | What it holds |
|---|---|
| `every_key_has_a_question_or_is_not_kept_yet` | Each `Key` stands once in `questions()` or in `NOT_YET`. |
| `no_text_holds_a_word_the_design_refuses` | Every text, page line, refusal and paragraph, as whole words in any case: codec, SDH, forced, PGS, lossless, bitrate, channel, channels, default, recommended, usual, usually, "most people", Dolby, DTS, TrueHD, Atmos, AC-3, AAC, FLAC, PCM, LPCM, VobSub, film. |
| `every_question_says_what_is_kept_and_what_is_left_out` | Every answer has a `gives` or its question a `detail`. But for `PlaysFirst`, a question's texts hold "left out", "Leave" or "without". |
| `keep_stands_before_leave_out_everywhere` | KC-6. |
| `the_first_question_counts_the_others` | Its number, 14, is that of the questions neither on `First` nor on `PlaysFirst`. |
| `a_later_question_stops_nobody_who_had_answered_everything` | A made-up set where `cuts` has `since: 2` and `before: Some("longest")` and is not answered. With `asked` 1, `open()` is empty, `unasked()` is `[Cuts]` and `answers()` has `Longest`. With `asked` null or 2 it is open. With `everything` it is neither. |
| `the_design_s_example_is_said_back` | Sound `[own, deu]`, every track, first `deu`, commentaries kept, the other kinds left out; subtitles `[deu]`, both, `foreign_parts` kept, `first_subtitles` `deu`; every version; 7 days. The five paragraphs: "You get the sound in the movie's own language and in German, every track of them. German plays first. Of two tracks in one language, the one for more speakers plays first. Tracks on which the makers talk over the movie are kept." "You get subtitles in German. They show by themselves when a movie plays in another language. If a movie has ordinary ones and ones for the deaf and hard of hearing, you get both. Subtitles for the parts in another language are kept." "You get every version of a movie that lazymkv finds." "Left out of the file: sound in other languages, the voice that describes the picture for blind viewers, tracks with only music, the sound of a small second picture, simpler copies, second copies of a track, subtitles in other languages, subtitles that are no dialogue, and further subtitles. They can be had again only from the disc, or from lazymkv's own copy, which is deleted 7 days after the movie is filed, or earlier when room is needed." "Not copied at all: extras and the 3D picture. They can be had again only from the disc." |
| `every_answer_is_said_back` | Changing any one shown answer of `todays_answers()` to any other changes the paragraphs. |

- [ ] **Step 2: Run**, expected FAIL to compile: `CARGO test -p lazymkv-core --locked --offline keep::`.
- [ ] **Step 3: Implement.** The texts come from the design's part 7 with KP3-R5's changes. The private functions behind
  `open`, `unasked` and `answers` take the set of questions as a parameter, for the made-up set. Run it again, expected
  PASS, and commit `core: the questions on what to keep, and the answers said back`.

### Task 3: The settings take the group
- **Files:** Modify `crates/core/src/settings.rs` (208 to 310, 393, 543, tests), `keep/mod.rs` (`before_choices`), the
  one line each in `plan()` and `decide()` that calls it, the tests of `tracks/audio/tests.rs` that set an old key,
  `crates/engine/src/store.rs` (435 to 459, tests 1207 to 1255), `owner.rs` (tests of `job_settings` 1189).
- **Consumes:** Tasks 1 and 2. **Produces:**
```rust
// Settings, where the two old keys stand today, each left out of the JSON when None:
pub prefer_most_channels: Option<bool>, pub original_language_first: Option<bool>, pub keep: Option<Keep>,
pub setup_done: Option<bool>,                                   // the last key, left out when None (KP3-R16)
impl Settings {
    /// `before_choices` without a group. Err: "not every question on what to keep is answered: cuts. Answer them with
    /// lazymkvctl keep ask".
    pub fn answers(&self) -> Result<Answers, String>;
    /// A group and `setup_done` in every case, and no old key (KP3-R1, KP3-R16).
    pub fn for_installation(self) -> Settings;
    /// `changes` merged in one level deep, as `settings_set` merges today; also for Task 9's stand-in.
    pub fn changed(&self, changes: serde_json::Map<String, serde_json::Value>) -> Result<Settings, ChangeRefused>;
}
pub enum ChangeRefused { Unreadable(String), Problems(Vec<SettingsProblem>) }
```

`keep_tuning_evidence` is off by default. `validate()` adds a problem with the key `keep` for each of
`Keep::problems()`, in the struct's order. `changed` first refuses the old keys, as problems: "prefer_most_channels is
no setting any more. Its place is keep.first_track: \"speakers\" or \"quality\"." and "original_language_first is no
setting any more. Its place is keep.first_language: \"own\" or a language." Then it merges, reads with `from_json`, goes
through `for_installation()` and sets `asked`, whatever the client sent for it: `SET` when `open()` and `unasked()` are
empty, else as the group held it before. `{"keep": null}` is a fresh group, so its `asked` is `null`.

- [ ] **Step 1: Write the failing tests:**

| Test | What it holds |
|---|---|
| `an_old_job_folder_keeps_todays_rules_and_an_old_installation_is_asked` | A file with `"prefer_most_channels": false` and no `keep`: as read, `answers()` is `before_choices` with `Quality`, and the key is written back. After `for_installation()`, `open()` holds 18 keys and the JSON no old key. |
| `a_group_with_an_open_question_gives_no_answers` | The sentence above, never `before_choices`. |
| `the_old_keys_are_refused_by_name` | `changed` with each and with both. |
| `a_change_of_one_answer_leaves_the_others` | `{"keep": {"commentaries": "keep"}}`. `{"keep": null}` opens every question, and `asked` is `null`. `{"keep": {"asked": 9}}` changes nothing. The last answer sets `asked` to 1. |
| `an_open_question_is_no_problem` | A fresh installation has no problem and takes `{"cache_mb": 512}`. |
| `an_installation_from_before_counts_as_set_up` | Without the key: on with a `staging_root`, off without one and for an absent file; `false` stays `false`. A job folder's file without it reads and is written without it. `changed` takes `{"setup_done": true}`. |
| `owner.rs`, `job_settings_follow_the_installation_when_a_job_s_own_do_not_read` (KP3-R15) | With every question answered the installation's answers, with one open the Err of `answers()`. |
| those that pin the old defaults (587, 627, 906, 917, 935, 1201, 1239, 1270) | The defaults raise no problem; evidence on without a root raises that of `tuning_root`. In `store.rs` an absent and an unreadable file give `Settings::default().for_installation()`. |

- [ ] **Step 2: Run**, expected FAIL to compile: `CARGO test -p lazymkv-core --locked --offline settings`.
- [ ] **Step 3: Implement.** `plan()` and `decide()` call `settings.answers()?`. No expected value of theirs changes.
  Run it again, then with `-- plan:: decision:: tracks::`, then `CARGO test -p lazymkv-engine --locked --offline --
  store:: job_settings`, expected PASS, and commit `core, engine: what to keep is one group of the settings`.

### Task 4: The settings block of the pinned documents
- **Files:** Modify the eight files of `crates/dev/src/cmd/decide/characterisation/`, and the tests in
  `crates/dev/src/cmd/plan.rs`, `cmd/decide.rs` and `crates/dev/tests/` that name the old default's problem.

No run makes these files again (R29.c1); they are edited by hand, in a commit of their own. In each, the lines
`"prefer_most_channels": true,` and `"original_language_first": true,` go, `"keep_tuning_evidence"` reads `false`, and
`"settings_problems"`, which held the one problem of the old default, reads `[]`. No other byte changes.

- [ ] **Step 1: Run** `CARGO test -p lazymkv-dev --locked --offline characterised`. Expected: FAIL for each file, at a
  path that ends in `settings`, for its keys. The test names only the first difference of a file.
- [ ] **Step 2: Edit** the lines inside `settings` in all eight and run it again. Expected: FAIL at `settings_problems`
  alone, "length 1 vs 0". Any other path, here or in Step 1, is a fault of Task 3. Edit that list, run `CARGO test -p
  lazymkv-dev --locked --offline -- characterised settings`, expected PASS, and commit `dev: the settings block of the
  pinned decisions has the new defaults`.

### Task 5: What the sheet asked, and what the user named
- **Files:** Modify `crates/core/src/tracks/audio.rs` (`AudioDecision` 291), `tracks/subtitle.rs` (`SubtitleDecision`
  511), `review_doc.rs` (`Item` 377, `Answers` 484, `audio_items` 883, `subtitle_items` 920, `build` 1150, `answers_of`
  1698), `ipc.rs` (`ReviewAction` 152, 360); `crates/ctl/src/review_cmd/` (`guided.rs` 104, `episodes.rs` 351 to 410,
  `one_line.rs` 177, `mod.rs` 193, 329, 361); `crates/engine/src/review_store.rs` (`Reviewed` 23, its literal 225),
  `owner.rs` (`PendingRefile` 1635, `PendingApproval` 1661, `review_action` 4880, `approval` 4922, `take_approval` 5038,
  `save_refile` 5226, the other literal 5238).
- **Consumes:** the doubts of plan 1's Task 4 and plan 2's Task 3.
- **Produces**, every new key left out when it holds nothing:
```rust
// AudioDecision, SubtitleDecision: the kept tracks that `commentary_detected`, `subtitle_ambiguous` is raised about,
// ascending; empty under `before_choices`.
pub in_doubt: Vec<u32>,
// review_doc.rs, Item: `in_doubt: bool`, a reason of its point is about this item (KP3-R13).
pub fn asked_items(doc: &ReviewDoc) -> BTreeSet<String>;        // the IDs of the items in doubt, of every title
// review_doc::Answers, the request `review_action`: every ID in the words with its word, a group's for each title.
pub named: BTreeMap<String, String>,
// engine: `Reviewed.asked: Vec<String>`, `Reviewed.named: BTreeMap<String, String>`
```

| Where | What |
|---|---|
| `build` | In doubt are, as KP3-R13 says: a sound or subtitle item whose track is in the decision's `in_doubt`, when its point has that reason; a title or episode item, when a reason raised its point. None of a filed job. |
| `lazymkvctl review` | It passes on a typed word also when it is what stands; what it prints stays as it is. Where `e` or an episode line sends the standing word for Enter, `Session.by_enter` keeps the ID, and `send` takes it out of `named`. |
| The engine | For a job with a group; without one both lists stay empty. `named` is refused with the sentence `answers_of` gives for its pairs. An approval with answers, labels and both lists empty goes on as today; any other goes through `take_approval`, after the same checks, and is recorded. A re-filing records what was named with its answers; its `asked` is empty. |

- [ ] **Step 1: Write the failing tests:**

| Test | What it holds |
|---|---|
| `tracks/audio`, `the_suspected_track_is_the_one_in_doubt` | Plan 1's lone English commentary beside a Spanish track: `[2]`. Nothing asked, or `today()`: empty, and no key in the JSON. |
| `tracks/subtitle`, `the_tracks_in_doubt_are_the_kept_ones` | One title for each row of plan 2's table of doubts: the kept ones of the pair, of the group, of those left to judge, or the one whose text disagrees. |
| `review_doc.rs`, `only_what_a_reason_is_about_was_asked` | Three kept sound tracks. `commentary_detected`: one ID; `original_language_missing`, `no_wanted_audio` or `audio_reference_unclear`: none; both kinds together: one. A show's group of two titles: the track in doubt of each. A filed job: none. |
| `answers_of_names_every_id` | `keep` on a track that stands as `keep`: no override, and `named` holds it. |
| `review_cmd`, `a_typed_word_that_stands_is_sent_as_named` | `k` on a kept track: the request holds `named` alone. Enter, and Enter after `e`: no `named`. A filed job: `NO_CHANGE_FILED`, no request. |
| `engine_review.rs`, `an_approval_that_only_confirms_writes_both_files` | The job with two subtitle tracks, approved with `named` alone: filed; `review.json` has no override and that one entry; the remembered file is there. Approved with nothing: neither file. A wrong ID is refused with "no item ... on this sheet". |
| `owner.rs`, `a_question_approved_as_it_stands_is_recorded` | A held job with `commentary_detected` about one track, approved without an answer: `asked` holds that track. The same job without a group: no `review.json`. |

- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline -- in_doubt was_asked every_id`: FAIL to compile.
- [ ] **Step 3: Implement.** `remember_answers` (`steps.rs` 3769) returns early only when the answers and both lists of
  every review are empty. Run it again, then `CARGO test -p lazymkv-ctl --locked --offline review_cmd`, `CARGO test -p
  lazymkv-engine --locked --offline -- review_store owner::` and `CARGO test -p fake-tools --locked --offline --test
  engine_review`, expected PASS, and commit `core, ctl, engine: a review records what was asked and what was named`.

### Task 6: A remembered file says who decided
- **Files:** Modify `crates/core/src/remembered.rs`, `decision.rs` (`remember` 666), `tracks/audio.rs` (`keep_orders`
  1156), `plan/mod.rs` (`assigned_roles` 956), `crates/dev/src/cmd/decide.rs` (981), `crates/engine/src/steps.rs`
  (`remembered_decision` 3784), `owner.rs` (4680, an identity alone, written without the new keys).
- **Consumes:** Task 5, `Keep`, `Settings::answers`, plan 2's `SubtitleOverride::Commentary`.
- **Produces**, every new key of a file left out when it holds nothing:
```rust
pub enum By { User, Rules }                                     // "user", "rules"
// Remembered: `by: Option<By>` for the list of titles, `keep: Option<Keep>`, the group the file was made under.
// AudioOverrideEntry, SubtitleOverrideEntry: `by: Option<By>`.
// AudioOverride::Keep: `order: Option<u32>`; None, never in a file, leaves the track where the rules place it.
impl Remembered {
    /// The file as `now` reads it: whole when `now` is `before_choices` or equals the answers of the file's `keep`
    /// (without one, those of today's rules), the mark aside; else the user's entries alone (KP3-R11), a "keep" without
    /// its place (KP3-R14). `work` is `Plan.wanted`.
    pub fn under(&self, now: &Answers, disc: &Disc, work: &Wanted) -> Cow<'_, Remembered>;
    /// True for a file that is whole and for a list by `User`, false for one by `Rules`. For a list without a mark:
    /// false when `cuts` is not `Every` and two or more of its titles are the feature or a cut.
    pub fn titles_apply(&self, now: &Answers) -> bool;
}
/// `Default`. `asked` and `named` hold those of all reviews of the job; of two words for one ID the later counts.
pub struct Made<'a> {
    pub earlier: Option<&'a Remembered>, pub keep: Option<&'a Keep>,
    pub asked: BTreeSet<String>, pub named: BTreeMap<String, String>,
}
// decision.rs: the last parameter of `remember`, `earlier`, becomes `made: &Made<'_>`.
```

**Who decided**, written only when the job has a group; all else is by `Rules`:

| What | |
|---|---|
| a track is the user's when | an answer of this job names it, its ID is in `asked` or `named`, or an entry of the user's in the earlier file, as `under` gives it, applied to it |
| the list of titles is the user's when | an answer names a title or the season, an ID in `asked` or `named` ends in ` title` or ` episode`, or the plan took its titles from an earlier list not by `Rules` |
| kept sound without a `kind` is stored | as `keep` with its place. `default` is the track's own when the rules decided. For the user's track it is true only when the answer or the word in `named` is "default", or the earlier entry of the user's says so |
| kept sound with a `kind` is stored | as `commentary` when it is the user's and of kind `Commentary`. Any other has no entry (KP3-R8) |
| a subtitle left out for its kind (`NotThatKind`) that is not the user's | has no entry, as KP3-R8 has it for sound: the same marks decide it again, and it can come back after a correction (KP2-E16) |
| all other tracks are stored | as plan 2's Task 4 leaves them |

**A file without marks** (KP3-R11) that is not read whole: which entries are the user's.

| Entry | Sound | Subtitles |
|---|---|---|
| `commentary` | yes, only the user's word writes it | the same |
| `keep` | when `decide_audio` with `AudioFacts::default()` and `Answers::before_choices(&Settings::default())` drops the track: by a flag, as a copy, for its language | when the DVD marks the track as the makers' comments |
| `keep` on any other track, and every `drop` | no | no |

- [ ] **Step 1: Write the failing tests**, in `decision.rs` where no other file is named:

| Test | What it holds |
|---|---|
| `a_file_says_who_decided_each_entry` | A track answered, one in `asked`, one in `named`, one by the rules: `user` three times, then `rules`. The list of titles: `rules`. `keep` is the job's group. |
| `a_job_from_before_writes_the_file_it_wrote` | Without a group the JSON holds neither `by` nor `keep`. |
| `a_changed_answer_leaves_only_the_user_s_own_entries` (Review Focus 2) | `under` the same answers is the file itself. Under `commentaries: keep` only the user's `drop` is left, and `titles_apply` is false for a list by `Rules`. |
| `a_kept_commentary_is_one_again_in_the_next_rip` (KP3-R8) | Commentaries kept, one marked by a flag; the job is held with `original_language_missing` and approved with one other answer. The commentary has no entry, and under the same answers it is named and placed as one again. With its ID in `named`: `commentary`. A named audio description: no entry. |
| `a_track_kept_by_hand_does_not_move_a_new_language` (KP3-R14) | The user kept the first English track with "keep"; then German is added and plays first: German stands first and is the default. With the word "default" the English track is. |
| `the_word_commentary_outlives_a_kept_track` | Commentaries kept, the user says "commentary": stored as `commentary`. Decided again with `leave_out`: `SaidCommentary`. |
| `remembered.rs`, `a_file_without_marks_is_the_user_s_only_where_the_old_rules_differ` | A Spanish movie, the answers `[own, deu]`. Left: `commentary` on an English track, `keep` on a flagged and on a French one. Gone: `keep` on the English and the Spanish track; `drop` on a German, a flagged and an English sound track, on a German and an English subtitle. Under `todays_answers()` and `before_choices` the file is whole. |
| dev's `decide.rs`, `an_old_file_keeps_no_new_language_out` (Review Focus 3) | The file that a decision under `before_choices` writes, without marks; then the same disc under sound `[own, deu]` and subtitles `[deu]`: German sound and subtitles are kept. |
| `plan/mod.rs`, `titles_only_the_rules_chose_are_planned_again` | The identity applies, and the evidence says "the titles of the earlier rip followed answers that have changed: the titles are planned". The same for a list without a mark that holds two versions, under `longest`; under `every`, and with one version, that list applies. |
| `a_rules_drop_does_not_outlive_a_correction` (from plan 2) | "Ordinary only": the file that a job without an answer writes has no entry for the track for the deaf. In the next rip, under the same answers, the user calls the ordinary track a commentary, and the one for the deaf comes back (KP2-E16). With the user's own `drop` on it the entry is there, by `user`, and the track stays out. |

- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline -- decision:: remembered:: titles`: FAIL.
- [ ] **Step 3: Implement.** `under` is called where entries are applied: in dev's `decide.rs` before
  `remembered_overrides`, and in `remember` for `earlier`. The 62 literals of the two entry types gain `by: None`, those
  of `Keep` read `order: Some(..)`, and the 18 of `Remembered` gain both new keys: `decision.rs`, `remembered.rs`,
  `plan/mod.rs`, dev's `cmd/decide.rs` and `cmd/plan.rs`, the engine's `store.rs` and `owner.rs`. Run it again, then
  `CARGO test -p lazymkv-dev --locked --offline -- remembered an_old_file` and `CARGO test -p lazymkv-engine --locked
  --offline store::`, expected PASS, and commit `core, dev, engine: a remembered decision says who made it`.

### Task 7: The sheet's words, and no title without sound
- **Files:** Modify `crates/core/src/ipc.rs` (`job_summary` 539), `crates/core/src/review_doc.rs` (`Item` 377,
  `NO_WANTED_AUDIO` 514, `audio_items` 883, `subtitle_items` 920, `answers_of` 1726, `check` 1928, `answer_line` 2138,
  `asked` 2175), its literals of `Item`, `crates/ctl/src/review_cmd/episodes.rs` (253, 413).
- **Consumes:** `Settings::answers`, `AudioTrack.kind`; plan 2's words for kept special and further subtitles stay.
- **Produces**, the fields left out of the JSON when false:
```rust
// Item: `commentary_stays: bool`, "commentary" on this item keeps the track: for sound `commentaries` is `keep`, for
// subtitles `special_subtitles`; false under `before_choices`. `special: bool`, a kept sound track with a `kind`.
// `out_by_rules: bool`, a track that is left out, and not by the user's own `drop`; false under `before_choices`.
/// The word is what stands, but for `keep` on a special item, which makes it programme sound (KP1-R4), and for `drop`
/// on an item that is `out_by_rules`, which keeps it out also after a correction (KP2-E16). Both exceptions are for a
/// typed word. Where `e` or an episode line sends the standing word for Enter (`Session.by_enter`, Task 5),
/// `answers_of` is told those IDs: their word still keeps a group's answer away from the title, but it is what stands
/// and gives no override, for `keep` on a special item too.
pub fn stands_as(item: &Item, word: &str) -> bool;              // `answers_of`, `episodes.rs`: where they compare today
```

- [ ] **Step 1: Write the failing tests:**

| Test | What it holds |
|---|---|
| `the_word_commentary_says_whether_the_track_stays` | Question and `answer_line` read "commentary (dropped)" without the field, "commentary (kept)" with it, for sound and subtitles. The lines pinned today stay. |
| `a_kept_commentary_stands_as_one` | A kept sound track of kind `Commentary` stands as `commentary`, one of another kind as `keep`; "keep" on either gives a `Keep`. |
| `a_lone_commentary_says_what_is_missing` | `no_wanted_audio` with a kept special track: "the only sound in your languages is a commentary or another special track, not the movie's own sound." |
| `a_refused_drop_says_why_the_job_waits` (from plan 1) | The menu names the only track in a chosen language (`would_leave_none`): the track is listed as kept and `no_wanted_audio` holds the job. The sheet says: "the disc's menu calls the only sound in your languages a commentary, so it may not be the movie's own sound." For a description, "a track for blind viewers". |
| `a_title_with_sound_is_not_approved_without_any` (KC-9) | Two sound tracks, both answered `drop`; one `drop`, one `commentary` with commentaries kept; no answer while both stand as `drop`; no answer while the one kept track is an audio description. Each is refused with "title t00-00800 would have no sound. Keep at least one of its sound tracks, or say that the title is not wanted." Accepted: one `keep`, also on that description; a title not wanted; one whose sheet lists no sound track; a hold after the copy; a filed job whose answers name no sound track of that title. |
| `the_sheet_names_what_was_left_out` (from plan 2) | The details of `title_left_out` and `unlisted_label_cut`, which no sheet and no summary shows today, are on the sheet and in the job's summary, whose notes are the record's alone today. Where a review or a remembered file assigned the titles, every `title_left_out` is left out, since it speaks of the plan's own choice. |
| `drop_on_a_track_that_is_out_already_counts` (from plan 2) | "Ordinary only": the ordinary track is called a commentary and the one for the deaf is answered `drop` in the same review. Both answers are stored and neither track is kept. A track left out as a commentary and now answered `drop` is stored as `drop`. Enter after `e` on either track, and on a kept audio description, gives no override. |
| `a_commentary_in_another_language_stays_on_the_sheet` (from plan 2) | A subtitle in a language that was not chosen, kept by an earlier `keep`, is called a commentary: it is left out and stays an item, so the word can be taken back. A `drop` that only the rules wrote for such a language makes no item: the entry's `by` (Task 6) tells the two apart. |
| `only_the_user_s_word_reads_as_the_user_s` (from plan 2) | A commentary known by the DVD's flag, TheDiscDB or the text, remembered and then left out after a changed answer: the sheet names the mark, not "you said it is a commentary". |

- [ ] **Step 2: Run**, expected FAIL to compile: `CARGO test -p lazymkv-core --locked --offline review_doc`.
- [ ] **Step 3: Implement.** An item's outcome is its answer, else what it stands as. It counts as sound when it is kept
  and not special, or when the answer is `keep` or `default`. Not wanted is read as `check_titles` and
  `review_tv::check_episodes` read it. `build` calls `answers()` once; its Err is the document's. Run it again, then
  with `review_tv`, then `CARGO test -p lazymkv-ctl --locked --offline review`, expected PASS, and commit `core, ctl:
  the review says what becomes of a commentary, and files no title silent`.

### Task 8: The gate
- **Files:** Create `crates/fake-tools/tests/engine_keep.rs`. Modify `crates/core/src/job.rs` (359 to 407),
  `job/tests.rs` (307), `ipc.rs` (579), `crates/engine/src/owner.rs` (`Drive` 1344, `on_arrived`, `route` 2717,
  `on_arrival` 2680, `on_removed` 3891, `snapshot` 4141, `settings_set` 4388), `notify.rs`, `testkit.rs` (1849, 2225).
- **Consumes:** `Settings::changed`, `Keep::open`, `todays_answers`. **Produces:**
```rust
// job.rs: WaitReason::Answers, "answers", the last of seven. No state of a job has it.
// ipc.rs, Snapshot, each `#[serde(default)]`: `keep_open: Vec<Key>`, `discs_waiting: Vec<DiscWaiting>`, by drive.
pub struct DiscWaiting { pub drive: String, pub label: Option<String>, pub reason: String }
// owner.rs, Drive: `waits: Option<DiscWaiting>`; `told: bool`, cleared by `on_arrived` and `on_removed` alone.
/// Why no new disc may start, None when one may: one line for each condition, the first that holds speaks.
fn new_disc_waits(settings: &Settings) -> Option<&'static str> {
    [answers_open(settings), setup_open(settings)].into_iter().flatten().next()
}
pub(crate) fn answers_wait(drive: &str) -> String;              // notify.rs, or a row of words.rs (KP3-R12)
```

| Reason | The words | In engine.log, after "<drive>: no job starts: " |
|---|---|---|
| `answers_open` | "lazymkv has to know first what to keep." | "the questions on what to keep are open" |
| `setup_open`: `setup_done` is not on | "the set-up is not finished yet." | "the set-up is not finished" |
| the notification | "The disc in drive D: waits. lazymkv has to know first what to keep. Answer its questions with lazymkvctl keep ask." | |
| the two older ones | "staging_root is not set." and "a setting has a problem: <key>: <problem>" | as today |

**The harness.** So that engine tests start jobs, `Folders::defaults()` writes `"keep": todays_answers()` and
`"setup_done": true`, and `merge_settings` treats `keep` as `tool_paths`, one level deep: `{"keep": {"commentaries":
"keep"}}` changes one answer, `{"keep": null}` opens every question. A test whose expected value changes under these
answers shows a fault, or is a KP3-E ruling with its reason.

- [ ] **Step 1: Write the failing tests** in `engine_keep.rs`, on `movie-direct`:

| Test | What it holds |
|---|---|
| `a_disc_put_in_before_the_answers_waits_and_the_last_answer_starts_it` | `{"keep": null}`, a disc in `tok0`: no job folder, no eject; the snapshot has 18 keys in `keep_open` and the disc with drive, label and reason. `settings_set` with all but `cuts`: still no job. With `cuts`: one snapshot follows, with no open question and no disc; the job is filed, and its `settings.json` holds the group with `asked` 1. |
| `one_notification_for_each_insertion_however_often_the_settings_change` | Three other settings change while the disc waits: one notification, `waiting`, `answers`, no job ID. The disc out and in again: two. |
| `a_disc_waits_until_the_set_up_is_finished` | `{"keep": null, "setup_done": false}`. With the last answer the disc is listed again with the second reason, and there is no second notification. `{"setup_done": true}` starts the job. |
| `a_known_disc_goes_on_while_a_question_is_open` | A filed job's disc is ejected; a job that waits for its disc takes it. |
| `a_disc_that_waits_for_a_folder_or_a_broken_setting_is_listed` | `staging_root` null, then a `settings.json` that does not read: `discs_waiting` with the reason, no notification. A walk that fails while the disc waits: it is listed no more. |
| `an_answer_that_opens_another_question_stops_the_next_disc_only` (Review Focus 1) | `{"keep": {"sound_languages": ["eng"], "first_language": null}}`, a job at a step that hangs. `sound_languages` becomes `["eng", "deu"]`: the job is filed, a new disc in `tok1` waits, `keep_open` is `["first_language"]`. |
| `a_settings_file_from_before_is_refused_by_name` (Review Focus 4) | Task 3's sentences; the file on disk is unchanged. |
| `a_client_hears_of_a_waiting_disc_without_connecting_again` (KP3-R7) | One more `snapshot` when the disc starts to wait, one when it stops, none for a disc that never waits. |

- [ ] **Step 2: Run** `CARGO test -p fake-tools --locked --offline --test engine_keep`, expected FAIL.
- [ ] **Step 3: Implement.** `new_disc_waits` is asked first in the `NewJob` arm, before the job's ID is made and before
  `token.take`; a disc that waited for the token comes through `route` again and is asked again. Every way out of
  `route` sets or clears `waits`, and a failed walk clears it. `settings_set` calls `Settings::changed` and answers as
  today; before it pushes, it clears each `waits` whose reason was the open questions when none is open any more.
- [ ] **Step 4: Run** it again, `CARGO test -p lazymkv-engine --locked --offline owner::` and `CARGO test -p
  lazymkv-core --locked --offline -- job ipc`, expected PASS (the other engine tests are CI's), and commit `engine: a
  new disc waits until lazymkv knows what to keep`.

### Task 9: `lazymkvctl keep`
- **Files:** Create `crates/ctl/src/keep_cmd.rs`, `keep_cmd/tests.rs`, `crates/ctl/examples/keep_ask.rs`. Move
  `review_cmd/peer.rs` to `crates/ctl/src/peer.rs`, `pub(crate)`. Modify `lib.rs` (126), `engine_cmds.rs` (20).
- **Consumes:** Tasks 1 to 3 and 8.
- **Produces:** the command `("keep", "keep [--json] | keep ask [--all] | keep set KEY=VALUE ...")`;
  `Peer::snapshot(&mut self) -> Result<Snapshot, Failure>`, the push every connection starts with; `keep_cmd::run(argv,
  env) -> i32`. Exit codes as elsewhere: 0; 1 when the engine refuses; 2 for a wrong argument; 4 without an engine.

| Form | What it does |
|---|---|
| `keep` | `say_back`, a blank line between paragraphs. With open questions, in its place: "Not answered yet:", the text of each, "No new disc is started until they are answered: lazymkvctl keep ask". |
| `keep --json` | `{"keep": .., "open": [..], "says": [..]}`; `says` is empty while a question is open. |
| `keep set` | Each word goes through `Keep::set`; a wrong key or value is exit 2 before anything is sent. One `settings_set` with the named keys alone, then the output of `keep`. |
| `keep ask` | At a terminal only, else exit 2 with "keep ask asks its questions at a terminal; use keep set KEY=VALUE". It walks `questions()` and asks those in `open()`, with `--all` those in `shown()`, worked out again after each answer. An answer that this run's answers no longer allow is open again. With nothing open: "Every question is answered. To go through them again: lazymkvctl keep ask --all". |
| its questions | `INTRO` once; for each page its lines; for each question the picture of the design's part 8: "Sound, 3 of 4" (counted among those shown on the page), the question, its detail, the answers with letters, lines of at most 100 columns, no mark on any answer. A language that can be kept has a letter; `AnyLanguage` is the line "Any language: type its name or its code. ? lists them." "Every language on the disc" and "No subtitles" stand alone. |
| its prompts | "a or b, or Enter to leave this open:"; with several answers "One or more, with commas between them, or Enter to leave this open:"; with `--all`, after the line "Your answer so far: Keep it.", "a or b, or Enter to leave it as it is:". Anything else: "That is none of the answers." and the prompt again. |
| its end | The output of `keep`, then "Save these answers? y saves them, anything else changes nothing:". `y` sends one `settings_set` with the changed keys, then "Saved. They count from the next disc." Else, and when the input ends: "Nothing was changed." |

- [ ] **Step 1: Write the failing tests** in `keep_cmd/tests.rs`, with a scripted peer as `review_cmd/tests.rs` has:

| Test | What it holds |
|---|---|
| `keep_ask_asks_says_back_and_saves_only_on_y` | A fresh group, "Everything" and three answers: four questions, and the request holds exactly four keys. With "n" there is no request. |
| `a_question_is_drawn_as_the_design_draws_it` | The whole picture for `commentaries`. |
| `enter_leaves_a_question_open_and_the_rest_is_saved`, `a_wrong_letter_asks_again` | As the names say, with the prompts above. |
| `languages_are_taken_by_name_code_and_letter` | `a, German, fr` gives `["own", "deu", "fra"]`. `Klingonese` gives "\"klingonese\" is not a language lazymkv knows." and the prompt again. |
| `keep_ask_all_shows_the_earlier_answer_and_marks_nothing` | The line "Your answer so far", and no letter set apart. |
| `an_answer_no_longer_possible_is_open_again` | First `deu`, then the sound languages without it: "What plays first" is asked again. |
| `an_input_that_ends_saves_nothing` (Review Focus 5) | "Nothing was changed.", no request; a peer that closes: exit 4. |
| `keep_set_changes_single_answers_and_says_them_back`, `keep_json_holds_the_three_parts` | As above; the usage lists `keep`. |

- [ ] **Step 2: Run**, expected FAIL to compile: `CARGO test -p lazymkv-ctl --locked --offline keep`.
- [ ] **Step 3: Implement.** The example is the stand-in for the owner's reading: `lazymkv_ctl::run` with the process's
  own terminal and arguments over `platform::fakes::MemoryIpc`. A thread answers for the engine: a snapshot with fresh
  settings, and `settings_set` through `Settings::changed`. It reads and writes no file.
- [ ] **Step 4: Run** it again, expected PASS, then `CARGO run -p lazymkv-ctl --example keep_ask --locked --offline --
  keep ask < /dev/null`, expected exit 2 with its sentence, and commit `ctl: lazymkvctl keep asks, sets and says back`.

### Task 10: The proof, the reading, the review, the documents (controller)
**Files:** `docs/phase5/what-to-keep.md`, the spec, the design, `README.md`, `docs/phase3/review.md` (122).

- [ ] **Step 1: The owner's answers on the recordings** (question 1). `CARGO build -p lazymkv-dev --locked --offline`.
  With `LAZYMKV_EVIDENCE` naming the evidence clone, run `plan` and `decide` over the recordings as plan 1's Task 0
  does, once with `--settings` holding `{}`, once with `{"keep": ..}` as `todays_answers()` is written. Compare titles
  and roles, the kept tracks with order, names and flags, and the file name. Each difference goes to the private ledger
  with its cause. Expected is one: a shorter version that is dropped silently today (the design, 9.6). Any other is a
  fault or a KP3-E ruling. The notes get counts alone; both output folders are deleted.
- [ ] **Step 2: Stop: the owner reads the texts a second time** (KO-8). Give one command to paste, Task 9's stand-in run
  with `keep ask`, which changes nothing. Name KP3-R5's changes and the four new refusals. What the owner changes goes
  into the data, its test and the design, in a commit of its own. Without a "good" the pull request is not marked ready.
- [ ] **Step 3: The whole-branch review:** a fresh opus reviewer over the whole diff with this plan's rulings, one
  commit of fixes, a second look at them. Delete the `target` folder.
- [ ] **Step 4: The documents.** The notes, a part of `docs/phase5/what-to-keep.md`: KP3-R and KP3-E with their cost if
  wrong, the counts of Step 1, what later plans take. The spec: R1, R3 to R6, D13, D20: "the owner's answers, no longer
  everybody's rule"; D16, D19, P3: evidence is off for new users; 5, 8.8, 11: the order of authority, the marks, KC-9;
  12: the reason `answers`; 13 and 13.1 point to the design; 14: the `keep` group in place of the two keys, and
  `setup_done`. The design gains the rulings that differ from its words (KP3-R9, R11, R13, R14).
- [ ] **Step 5: The README.** "Getting started" gets the step `.\lazymkvctl.exe keep ask` after the settings. In the
  example `"setup_done": true` takes the place of the line on tuning evidence, with one line below: "Without the app,
  `setup_done` says that the set-up is finished; lazymkv starts no disc before." The paragraph on tuning evidence says
  that it is off unless turned on. "Everyday commands" gains `keep`; "What ends up in the file" and "Languages" name the
  user's answers. `docs/phase3/review.md`: the word in brackets follows the answer.
- [ ] **Step 6: Commit** `docs: the questions on what to keep`, and **stop for the owner:** the word to push the branch
  and open the draft pull request. Report every KP3-E ruling with its reason. Read CI on the pushed head. Each fix that
  is pushed, and marking it ready, is asked for again. The merge is the owner's.
- [ ] **Step 7: Before an install on the mini PC**, asked for by its own name: tell the owner that no new disc starts
  there until `lazymkvctl keep ask` was answered (KO-1), and do Task 0's Step 2 if it is still open. Save its
  `settings.json` aside. Once an answer is saved, the build of before refuses the file for its unknown keys
  (`settings.rs` 204) and starts no job (`store.rs` 445). To go back: stop the engine, install that build, put the saved
  file in place. Jobs made since cannot go on under it: their own `settings.json` holds the new keys.

## Not in this plan

- Passes that no answer needs any more: pull request 4; until then every pass runs. The trials on real discs: after it.
- The question on extras, and what is shown and told of a later question (KP3-R4): pull request 6. The 3D picture: KO-7.
- The app, what else its design asks of the engine, and the words "in the app, or".
