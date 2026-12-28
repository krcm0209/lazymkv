# What to Keep, 1 of 6: the Sound Rules Take the Answers. Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Which sound tracks a film keeps, in which order and under which names, follows a set of answers in place of
rules fixed in code. Nobody can change the answers yet, and nothing the owner sees changes.

**Architecture:** A new module `core::keep` holds the answers (`Answers`), the list of all choices (`Key`), and the
languages of one work in their order (`Languages`). `decide_audio` takes `&Answers` in place of `&Settings`. Every
caller passes `Answers::before_choices(settings)`, which is today's rules, so every recorded plan and decision stays
byte for byte as it is. A track that is kept although it is a commentary or the like carries what it is (`SoundKind`),
from which its name, place and file flags follow.

**Tech Stack:** Rust (the workspace toolchain, `serde`), GitHub Actions (`ci.yml`), `mkvmerge` (82 is the oldest
that CI runs).

**Spec:** `docs/superpowers/specs/2026-12-27-what-to-keep-design.md` ("the design"): parts 5, 5.1, 6 (`Answers` and
`before_choices`), 9.1 to 9.4 for sound, 12 (pull request 1), 13. Beside it `docs/superpowers/specs/
2026-10-04-lazymkv-design.md` ("the spec"), 8.6, 8.8, 8.10.

**When:** any time. It touches no file of the menu runtime's step 3. Phase 4b adds review reasons to `review.rs` and
`review_doc.rs`; whoever is second merges main first. Line numbers are those of main `4b199eef`.

## The six plans

| Plan | Needs | File |
|---|---|---|
| 1. The sound rules take the answers | nothing | this one |
| 2. The subtitle and title rules take them | 1 | `2026-12-27-keep-2-subtitles-and-titles.md` |
| 3. The questions, the settings, the gate | 2 | `2026-12-27-keep-3-questions.md` |
| 4. Skipped passes | 3 | `2026-12-27-keep-4-skipped-passes.md` |
| 5. Expected times and progress | none of these; the menu runtime's step 3 | `2026-12-27-keep-5-expected-times.md` |
| 6. Extras kept | 3 | `2026-12-27-keep-6-extras.md` |

## Global Constraints

- The Mac's command prefix, written `CARGO` below: `env RUSTUP_AUTO_INSTALL=0 CARGO_INCREMENTAL=0
  CARGO_PROFILE_DEV_DEBUG=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models"
  cargo`. Every run adds `--locked --offline`. Never shorten it.
- Few local builds (the owner, 2026-12-27): a task builds only the crate it changes, with a test filter, never
  `--workspace`. The whole suite, clippy and rustfmt are CI's, on the draft pull request. One `target` folder for this
  worktree, never shared with another worktree, deleted when the work waits for the owner.
- No new crate: `Cargo.lock` does not change. The protocol stays at `v` 1.
- Commits are signed through the global git config as it stands, with no attribution line of any kind, never with
  `--no-gpg-sign` or `--no-verify`. The controller commits, one commit per task; an implementer never does. After
  each: `git log -1 --format='%G? %an <%ae> %cn <%ce>%n%B'` shows `G` and the owner's noreply identity.
- Nothing is pushed, no pull request is opened or marked ready, nothing is merged and nothing is installed on the
  mini PC without the owner's word for that one thing.
- Every subagent is given a `model`: sonnet for Tasks 1 and 6, opus for Tasks 2 to 5 and for the reviews.
- The repository is public: no title of the owner's discs, job ID, fingerprint, host, share, path or user name.
  `scripts/phase0/check-names.sh` exits 0 before every commit.
- `core` stays pure: no file, clock, process or network (RP19).
- With `Answers::before_choices`, every plan and every decision document stays byte for byte as it is (the design,
  part 13). A new key in a document is left out when it holds nothing.
- Documents: plain short sentences, no long dashes, lines of at most 120 columns, no Mermaid diagrams.
- Rulings made while building are labelled KP1-E1, KP1-E2 and so on in the ledger
  `.superpowers/sdd/2026-12-27-keep-1/progress.md` (git-ignored).

## Questions for the owner

"Yes, as recommended" takes both.

1. **How a kept special track is called in the player.** The name says what it is, then the format.
   - (a) **"Commentary (Dolby Digital 2.0)"** (*recommended*): what it is stands apart from the format.
   - (b) "Commentary Dolby Digital 2.0".
2. **The proof on your own recordings.** The design promises that every recorded title is decided as before. CI does
   not have your recordings.
   - (a) **Two builds of the tool crate on the Mac** (*recommended*), one before the first change and one after the
     last. Its answers for every recording are compared byte for byte.
   - (b) No such build: CI's made-up discs alone prove it.

## This plan's rulings

- **KP1-R1. `Wanted` stays as it is written.** The design says it becomes a list. `Plan.wanted` stands in every plan
  document, and those may not change. So `Wanted` goes on saying what the film's own language is, and the new
  `keep::Languages` is the list, made from the answers and `Wanted`. If wrong: a plan document does not show the
  chosen languages, which its settings block shows from pull request 3 on.
- **KP1-R2. `LangGroup` gains one spelling, `other`**, for a chosen language that is neither the film's own nor
  English. Tracks are ordered by `Languages`, not by the group.
- **KP1-R3. What the mark `Answers.before_choices` does here.** The design names two uses (a shorter version, every
  recorded result). Byte-for-byte equality needs more: the reference comes from today's `reference_of`, the reasons and
  notes of 8.6 from today's `gaps` and `apply_verdicts`; the user's word "commentary" is read after the disc's marks and
  drops with `remembered` or `reviewed`; and a track the user said "keep" to still raises its verdict's reason. If
  wrong: an old job filed again would show another reason than the first time.
- **KP1-R4. The user's word outranks every mark.** "Keep" makes a track programme sound, "commentary" makes it a
  commentary and nothing else, and "drop" drops it. Under `before_choices` KP1-R3 holds.
- **KP1-R5. A simpler copy belongs to the nearest earlier sound track of the same language that is no copy itself.**
  Without one it is left out. A copy never makes a later track a "same track twice", and is never one itself. Whether
  it stays is settled last, after the menu and after `sound_tracks: first`, so it never outlives its track. If wrong: a
  copy that equals an earlier track stays beside it.
- **KP1-R6. A special track, that is one with a `kind`, a simpler copy included, gets no `original` flag** and is never
  the default, so that no player picks it for that. When only special tracks are kept, none is the default, and the job
  is held with `no_wanted_audio`.
- **KP1-R7. A track that is several kinds** is named after the first of: commentary, audio description, music only,
  music and effects, picture in picture.
- **KP1-R8. `original_language_missing` for an English film** is raised only when programme sound in another language
  is kept and none in English or without a language is. When nothing is kept, `no_wanted_audio` says it already.
- **KP1-R9. The two new `mkvmerge` flags are written for every sound track**, yes or no, as the others are, since
  MakeMKV sets its own. A layout document holds them only when they are yes.
- **KP1-R10. The third condition of `audio_reference_unclear`** (the design, 9.3: "or the levels ran because of the
  second row of 10.1") is read as: the track to measure against is in a language that is not kept.

## Where each part is built

| The design says | Task | The test that pins it |
|---|---|---|
| Every reason names its choice or says why it is no taste (5) | 2 | `every_reason_names_its_choice_or_says_why_it_is_no_matter_of_taste` |
| The languages, in their order (9.2) | 1, 3 | `every_language_stands_in_the_disc_s_order_after_the_first_one` |
| Kinds kept or left out, two kinds, the user's word (5, 5.1) | 3 | `a_track_of_two_kinds_is_left_out_when_one_of_them_is` |
| Names, place, never the default (9.4) | 3 | `a_kept_commentary_is_named_stands_last_and_never_plays_first` |
| The simpler copy, the same track twice (5.1) | 3 | `a_simpler_copy_follows_its_track_and_never_outlives_it` |
| The track to measure against (9.2) | 4 | `the_reference_is_the_film_s_own_language_also_when_it_is_left_out` |
| One track for each language (5.1) | 4 | `one_for_each_language_keeps_the_one_that_plays_first` |
| What is still asked (9.3) | 4 | `a_lone_commentary_is_not_filed_as_the_film_s_sound` |
| The menu names a kind, the answer decides (5.1, 9.2) | 5 | `the_menu_marks_a_commentary_that_is_kept` |
| The file's flags (9.4) | 6 | `a_commentary_flag_is_written_and_checked` |
| Nothing changes for today's rules (13) | 3 to 7 | the tests of today, and Task 7's comparison |

## Review Focus

1. A disc with two commentaries in the film's language and one marked track in a language nobody chose, with
   commentaries kept. Expected: both, after all other sound, in the disc's order; the third is left out for its
   language. Task 3, `a_commentary_in_a_language_not_chosen_is_left_out`.
2. A film whose own language TMDb does not know, with "the film's own language" as the only choice. Expected: every
   track with a language is left out, the job is held with `no_wanted_audio`, and nothing is filed silent. Task 4,
   `an_unknown_own_language_adds_nothing_and_the_job_asks`.
3. One language chosen twice, as "own" and by its code. Expected: one group, one first track. Task 1,
   `own_and_its_code_are_one_language`.
4. The user keeps a marked track in review, with one track for each language. Expected: it stays beside the one that
   plays first. Task 4, `a_track_the_user_kept_stays_beside_the_first_one`.
5. The menu calls the only track of the film a commentary, and commentaries are kept. Expected: it stays, unnamed as
   one, and nothing is asked. Task 5, `a_menu_that_disputes_the_reference_marks_nothing`.

## File structure

| File | Change |
|---|---|
| `crates/core/src/keep/mod.rs` (new), `lib.rs` | `Key`, `Governs`, the answers' types, `Answers`, `before_choices` |
| `crates/core/src/keep/languages.rs` (new) | `Languages`: which languages are kept and in which order |
| `crates/core/src/tracks/mod.rs` | `SoundKind` |
| `crates/core/src/tracks/audio.rs`, `audio/tests.rs` | the rule over answers; `audio/tests/choices.rs` (new), a child module of `tests`, for the new tests |
| `crates/core/src/decision.rs` | one line: `decide` makes the answers |
| `review_tv.rs` 2996, `tracks/layout.rs` 219, `review_doc.rs` 2561 (core), `crates/dev/src/cmd/sheet.rs` 462 | `kind: None` in the tests' `AudioTrack` literals |
| `crates/core/src/review_doc.rs` | the words of the two new reasons |
| `crates/core/src/tracks/layout.rs`, `verify.rs`, `crates/tools/src/mkvmerge.rs` | the two flags |
| `docs/phase5/what-to-keep.md` (new), the spec's 8.6 and 8.10 | Task 7 |

---

### Task 0: Start (controller)

- [ ] **Step 1: The answers** to the two questions go into the ledger. Another answer than the recommended one is
  worked into the plan first, in its own commit.
- [ ] **Step 2: The base.** `git fetch origin`, merge `origin/main` into the branch. Read
  `git diff 4b199eef -- crates/core/src/tracks crates/core/src/review_doc.rs crates/core/src/decision.rs` and write to
  the ledger what moved.
- [ ] **Step 3: The recorded answers before the change** (question 2). `CARGO build -p lazymkv-dev --locked --offline`.
  With `LAZYMKV_EVIDENCE` naming the evidence clone in the main checkout, run `lazymkv-dev decide <slug> <label>` for
  every slug and every label that has a `mkvmerge.json` and a `rip-summary.json` or `extract-summary.json`, and
  `lazymkv-dev plan <slug>` for every slug with a `scan.txt`. Where a menu map of the disc is at hand, `decide` runs
  once more with `--menu`. Two made-up answer files, one with "commentary" and one with "keep" on every sound track of
  the recording but the first, are given with `--overrides` on one recording that has a flagged or described track,
  since the recordings hold no user's words. Each output goes to `.superpowers/sdd/2026-12-27-keep-1/before/`, which git
  ignores and which holds private titles: it is never listed in chat and is deleted in Task 7. Write the number of files
  to the ledger.

### Task 1: The answers and the languages

**Files:**
- Create: `crates/core/src/keep/mod.rs`, `crates/core/src/keep/languages.rs`
- Modify: `crates/core/src/lib.rs`

**Interfaces:**
- Consumes: `settings::Settings` (`prefer_most_channels`, `original_language_first`), `lang::{Wanted, norm_lang,
  is_english, is_no_language}`.
- Produces, all `pub`, with `Clone, Debug, PartialEq, Eq` (and `Copy` where no field forbids it):

```rust
/// Every key of the `keep` group, in the order of the design's part 6. `as_str` gives the key's name.
pub enum Key {
    Scope, SoundLanguages, SoundTracks, Commentaries, SoundForBlind, MusicOnly, PictureInPicture, SimplerCopy,
    SameTrackTwice, FirstLanguage, FirstTrack, FirstSubtitles, SubtitleLanguages, SubtitlesForDeaf, ForeignParts,
    SpecialSubtitles, FurtherSubtitles, Cuts, Extras, Picture3d,
}
/// What decides over a reason for leaving something out: the user's choices, or a fact, with why it is no taste.
pub enum Governs { Choice(&'static [Key]), Fact(&'static str) }

pub enum Language { Own, Code(String) }            // a three-letter code as `lang::norm_lang` gives it
pub enum SoundLanguages { Every, List(Vec<Language>) }
pub enum SubtitleLanguages { Every, None, List(Vec<Language>) }
pub enum KeepOrLeave { Keep, LeaveOut }
pub enum SoundTracks { Every, First }
pub enum FirstTrack { Speakers, Quality }
pub enum FirstSubtitles { None, Language(Language) }
pub enum DeafSubtitles { Both, Ordinary, ForDeaf }
pub enum Cuts { Every, Longest, Cinema }

/// One field for each key but `scope`, named as the key.
pub struct Answers {
    pub sound_languages: SoundLanguages, pub sound_tracks: SoundTracks, pub commentaries: KeepOrLeave,
    pub sound_for_blind: KeepOrLeave, pub music_only: KeepOrLeave, pub picture_in_picture: KeepOrLeave,
    pub simpler_copy: KeepOrLeave, pub same_track_twice: KeepOrLeave, pub first_language: Language,
    pub first_track: FirstTrack, pub first_subtitles: FirstSubtitles, pub subtitle_languages: SubtitleLanguages,
    pub subtitles_for_deaf: DeafSubtitles, pub foreign_parts: KeepOrLeave, pub special_subtitles: KeepOrLeave,
    pub further_subtitles: KeepOrLeave, pub cuts: Cuts, pub extras: KeepOrLeave, pub picture_3d: KeepOrLeave,
    /// Only `before_choices` sets it (KP1-R3).
    pub before_choices: bool,
}
impl Answers {
    pub fn before_choices(settings: &Settings) -> Answers;
    /// The answer to a question of "keep it" or "leave it out"; None for a key of another kind.
    pub fn keeps(&self, key: Key) -> Option<bool>;
}

/// The languages one work keeps for one kind of track. `place` orders them.
pub struct Languages { /* private */ }
impl Languages {
    pub fn of_sound(answers: &Answers, work: &Wanted) -> Languages;
    pub fn contains(&self, code: &str) -> bool;
    /// `code`'s place among the languages, 0 for the first; `disc` lists the codes of the disc's tracks in disc
    /// order, which orders the languages when every one is kept. None for a language that is not kept.
    pub fn place(&self, code: &str, disc: &[&str]) -> Option<usize>;
}
/// The codes of the film's own language: `Wanted.original`; `["eng"]` for an English work; None while unknown.
pub fn own_language(work: &Wanted) -> Option<Vec<String>>;
```

- [ ] **Step 1: Write the failing tests.** In `keep/mod.rs`: `the_keys_are_the_design_s_twenty_in_order` (the
  spellings of part 6, `picture_3d` last), and

```rust
#[test]
fn before_choices_is_today_s_rules() {
    let today = Answers::before_choices(&Settings::default());
    assert_eq!(today.sound_languages, SoundLanguages::List(vec![Language::Own, Language::Code("eng".into())]));
    assert_eq!(today.sound_tracks, SoundTracks::Every);
    for key in [Key::Commentaries, Key::SoundForBlind, Key::MusicOnly, Key::PictureInPicture, Key::SimplerCopy,
                Key::SameTrackTwice, Key::SpecialSubtitles, Key::FurtherSubtitles, Key::Extras, Key::Picture3d] {
        assert_eq!(today.keeps(key), Some(false), "{}", key.as_str());
    }
    assert_eq!(today.keeps(Key::ForeignParts), Some(true));
    assert_eq!(today.keeps(Key::Cuts), None);
    assert_eq!((today.first_language, today.first_track), (Language::Own, FirstTrack::Speakers));
    assert_eq!(today.first_subtitles, FirstSubtitles::Language(Language::Code("eng".into())));
    assert_eq!(today.subtitle_languages, SubtitleLanguages::List(vec![Language::Code("eng".into())]));
    assert_eq!((today.subtitles_for_deaf, today.cuts), (DeafSubtitles::Both, Cuts::Every));
    assert!(today.before_choices);
    let other = Settings { prefer_most_channels: false, original_language_first: false, ..Settings::default() };
    let other = Answers::before_choices(&other);
    assert_eq!((other.first_language, other.first_track), (Language::Code("eng".into()), FirstTrack::Quality));
}
```

  In `keep/languages.rs`, with a helper `sound(list: SoundLanguages, first: Language, original: Option<&str>)` that
  edits `before_choices` and calls `of_sound`:
  - `the_first_language_stands_first_then_the_list`: `[own, eng, deu]`, first `deu`, a Spanish film: `deu` 0, `spa` 1,
    `eng` 2, `fra` None.
  - `own_and_its_code_are_one_language`: `[own, spa]`, a Spanish film: `spa` 0, and `Languages::place("eng", ..)` None.
  - `both_three_letter_forms_are_one_language`: `[deu]` contains `ger` and `GER`; for TMDb's `cn`, `own` holds `zho`,
    `chi` and `yue` at one place.
  - `an_unknown_own_language_adds_nothing`: `[own]` with None, `xx` and `qq`: contains nothing.
  - `every_language_stands_in_the_disc_s_order_after_the_first_one`: `Every`, first `own`, a Spanish film, disc
    `["fra", "eng", "spa", "fra"]`: `spa` 0, `fra` 1, `eng` 2.
  - `an_english_film_s_own_language_is_english`: `[own]` with `en`, and `[eng]` with any film, contain `eng`, `en` and
    `EN`, as `is_english` does today (`norm_lang` leaves `en` as it is).
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline keep::`. Expected: FAIL to compile.
- [ ] **Step 3: Implement** both files. A code that names no language (`is_no_language`) is never contained.
- [ ] **Step 4: Run** the same command. Expected: PASS.
- [ ] **Step 5: Commit** `core: the answers to what is kept, and today's rules as one set of them`.

### Task 2: The rule takes the answers, and nothing changes

**Files:**
- Modify: `crates/core/src/tracks/audio.rs` (`AudioDrop` 85, `LangGroup` 187, `rank_key` 446, `guards` 520,
  `decide_audio` 573, `rule_drop` 825, `group_order` 887), `tracks/audio/tests.rs`, `tracks/mod.rs`,
  `decision.rs` 286, `review_doc.rs` 779, and the literals of `AudioTrack` that the file structure names
- Create: `crates/core/src/tracks/audio/tests/choices.rs`, declared as `mod choices;` in `tests.rs`, so that it can use
  that file's private helpers

**Interfaces:**
- Consumes: Task 1.
- Produces:
  - `decide_audio(title: &Title, work: &Wanted, facts: &AudioFacts<'_>, answers: &Answers) -> AudioDecision`
  - `rank_key(track: &AudioTrack, first: FirstTrack) -> (i64, i64, i64, i64, i64, i64, i64)`,
    `guards(ranked: Vec<AudioTrack>) -> Vec<AudioTrack>`
  - `LangGroup::Other` (`"other"`), between `English` and `NoLanguage`
  - `AudioDrop::NotFirst` (`{"why": "not_first"}`) and `AudioDrop::SaidCommentary` (`{"why": "said_commentary"}`)
  - `AudioDrop::choice(&self) -> Governs`
  - `tracks::SoundKind { Commentary, AudioDescription, MusicOnly, MusicAndEffects, PictureInPicture, SimplerCopy }`,
    `Copy`, serde snake_case, `as_str`, `ALL` in that order, `name(self) -> &'static str` ("Commentary", "Audio
    description", "Music only", "Music and effects", "Picture in picture", "Simpler copy"), `key(self) -> Key`
  - `AudioTrack.kind: Option<SoundKind>`, `#[serde(default, skip_serializing_if = "Option::is_none")]`; None for the
    film's own sound

- [ ] **Step 1: Write the failing test** in `audio/tests/choices.rs`:

```rust
#[test]
fn every_reason_names_its_choice_or_says_why_it_is_no_matter_of_taste() {
    use Key::*;
    let described = |kind| AudioDrop::Described { kind };
    let menu = |role| AudioDrop::Menu { role };
    for (reason, keys) in [
        (AudioDrop::Derived, &[SimplerCopy][..]),
        (AudioDrop::Flagged { flags: 1 }, &[Commentaries]),
        (AudioDrop::Flagged { flags: 2 }, &[Commentaries]),
        (AudioDrop::Flagged { flags: 4 }, &[SoundForBlind]),
        (AudioDrop::Flagged { flags: 5 }, &[Commentaries, SoundForBlind]),
        (AudioDrop::Secondary, &[PictureInPicture]),
        (AudioDrop::Duplicate { of: 1 }, &[SameTrackTwice]),
        (described(DescriptionKind::Commentary), &[Commentaries]),
        (described(DescriptionKind::AudioDescription), &[SoundForBlind]),
        (described(DescriptionKind::IsolatedScore), &[MusicOnly]),
        (described(DescriptionKind::MusicAndEffects), &[MusicOnly]),
        (AudioDrop::UnwantedLanguage, &[SoundLanguages]),
        (AudioDrop::NotFirst, &[SoundTracks]),
        (AudioDrop::SaidCommentary, &[Commentaries]),
        (menu(AudioRole::Commentary), &[Commentaries]),
        (menu(AudioRole::AudioDescription), &[SoundForBlind]),
    ] {
        assert_eq!(reason.choice(), Governs::Choice(keys), "{reason:?}");
    }
    for reason in [AudioDrop::Remembered, AudioDrop::Reviewed] {
        assert!(matches!(reason.choice(), Governs::Fact(why) if !why.is_empty()), "{reason:?}");
    }
}
```

  Extend `a_drop_reason_is_written_with_its_why_tag` and `the_language_groups_and_alignments_spell_as_serde_writes_them`
  by the new spellings.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline tracks::audio`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** `choice()` is a `match` without a wildcard. `group_order` goes; `rank_and_order` groups by
  `Languages::place`, then the tracks without a kept language in one group. `group_of` goes by the language alone:
  `Original` for the film's own when it is not English, `English`, `Other` for another chosen language, else
  `NoLanguage`. `notes_of` compares the tracks of one `Languages::place`, not of one `LangGroup`, since two languages
  can both be `Other`. `decide` in `decision.rs` calls `decide_audio(title, &wanted, &audio_facts,
  &Answers::before_choices(settings))`. In `review_doc.rs` the two new reasons read: "dropped: another track of its
  language plays first, and you keep one for each language" and "dropped: you said it is a commentary, and commentaries
  are left out". In the old tests only the call changes: a helper `today() -> Answers` stands for `Settings::default()`,
  and tests with other settings pass them through `before_choices`, and the literals of `AudioTrack` gain `kind: None`.
  No expected value of an old test changes, `LangGroup::ALL` aside.
- [ ] **Step 4: Run** `CARGO test -p lazymkv-core --locked --offline`. Expected: PASS, with every old expected value.
- [ ] **Step 5: Commit** `core: the sound rule reads the answers, and each reason names its choice`.

### Task 3: Kinds, languages, copies

**Files:**
- Modify: `crates/core/src/tracks/audio.rs` (`rule_drop`, `settle`, `arrange`, `finish`, `notes_of`),
  `tracks/audio/tests/choices.rs`

**Interfaces:**
- Produces: what a track is, and whether it stays, as the design's part 5 says. Private to the file:
  `kinds_of(stream, described, action) -> Vec<SoundKind>` (KP1-R4, KP1-R7) and
  `copied_from(title, stream) -> Option<u32>` (KP1-R5).

The rules, in the order they are asked for each stream:

1. The user said "keep": it stays, as programme sound.
2. The first of these that holds drops it: `Derived`, when `simpler_copy` is `leave_out` or it has no track it was made
   from; `Flagged`, with only the bits whose answer is `leave_out`; `Secondary`; `Duplicate`, only while
   `same_track_twice` is `leave_out` and never for a simpler copy (KP1-R5); `Described`, with the first described kind
   whose answer is `leave_out`; `UnwantedLanguage`, when it has a language and `Languages` does not hold it.
3. The user said "commentary": the marks of the disc and of TheDiscDB no longer count (KP1-R4), and it is
   `SaidCommentary` when `commentaries` is `leave_out`. The language still counts.
4. The user said "drop": `Remembered` or `Reviewed`, when nothing of 2 dropped it already, as today.
5. It stays. A simpler copy that is still here goes at the end with `Derived` when its track is not in the final list.

- [ ] **Step 1: Write the failing tests** in `tests/choices.rs`. `chosen(edit)` is `everything()` (every language, `own`
  first, `Speakers`, every track, every kind kept, `before_choices: false`) edited by a closure. `decide_chosen(title,
  original, facts, answers)` calls `decide_audio`.
  - `a_kept_commentary_is_named_stands_last_and_never_plays_first`: an English film with `with(dd("eng", "2",
    "192 Kb/s"), 22, "1")` as stream 1 and `truehd("eng", "8")` as stream 2: order `[2, 1]`, names `["TrueHD 7.1",
    "Commentary (Dolby Digital 2.0)"]`, kinds `[None, Some(Commentary)]`, defaults and originals `[true, false]`, no
    note on stream 1, no review.
  - `each_kind_has_its_name`: one track each of flag 4, flag 512, and TheDiscDB's `IsolatedScore` and
    `MusicAndEffects` (a record built as in the test whose name starts with `thediscdb_descriptions_drop_audio`):
    "Audio description (…)", "Picture in picture (…)", "Music only (…)", "Music and effects (…)".
  - `a_track_of_two_kinds_is_left_out_when_one_of_them_is`: flags 5, `sound_for_blind` left out: dropped with
    `Flagged { flags: 4 }`; with both kept, the name starts with "Commentary".
  - `a_commentary_in_a_language_not_chosen_is_left_out` (Review Focus 1).
  - `only_the_chosen_languages_are_kept`: `List([deu])`, a Spanish film with `spa`, `deu`, `eng` and a track without a
    language: kept `[deu, none]`, `group` of the first `Other`, its `original` false, the others `UnwantedLanguage`.
  - `every_language_is_kept_with_the_first_one_leading`: first `deu`; a Spanish film with `fra`, `spa`, `deu`: order
    `deu, fra, spa`.
  - `a_simpler_copy_follows_its_track_and_never_outlives_it`: `office_title_1()` with copies kept: order `[1, 2, 3, 4]`,
    kinds of 2 and 4 `SimplerCopy`, their names as today's, their `original` false; with stream 3 dropped by the user, 4
    goes too with `Derived`.
  - `the_same_track_twice_is_kept_only_when_asked`: `office_title_1()` with `twin_md5()`: kept `[1, 2, 3, 4]`; with
    `same_track_twice` left out `[1, 2]`, and 3 is `Duplicate { of: 1 }`.
  - `the_user_s_word_commentary_follows_the_general_answer`: `AudioOverride::Commentary` in review and in a remembered
    file: kept and named when commentaries are kept, `SaidCommentary` when not; with `before_choices`, `Reviewed` and
    `Remembered` as today.
  - `today_the_marks_speak_before_the_user_s_word`: with `today()` and the word "commentary" on a stream with flag 4,
    with flag 512 and with a described audio description: `Flagged { flags: 4 }`, `Secondary`, `Described`, as before.
  - `a_marked_track_the_user_kept_is_the_film_s_own_sound`: `Keep` on a flagged track: `kind` None, no name of a kind.
  - `a_track_the_user_adds_stands_before_a_kept_commentary`: a Spanish film, `List([eng])`, a flagged English commentary
    (2) kept, and `Keep { order: 1, default: false }` for the Spanish track (1): order `[1, 2]`, default 1.
  - `two_other_languages_are_not_compared_in_one_note`: a lossy German 5.1 track and a lossless French stereo one, both
    kept: no `LosslessOriginalAvailable` and no `LossyBeforeLossless`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline tracks::audio`. Expected: the new ones fail.
- [ ] **Step 3: Implement.** The order of the file: programme tracks by `Languages::place`, programme tracks without a
  kept language, then the special tracks in the same order of languages and then of the disc; each simpler copy right
  after its track. Rank, guards, `keep_orders`, the default and `notes_of` run over programme tracks only, and the
  special tracks are appended after that. A special track's name is `"{kind} ({codec name as today})"`. A simpler copy's
  name is today's.
- [ ] **Step 4: Run** the same command. Expected: PASS, the old tests too.
- [ ] **Step 5: Commit** `core: kinds, languages and copies of sound follow the answers`.

### Task 4: The track to measure against, one for each language, and what is asked

**Files:**
- Modify: `crates/core/src/tracks/audio.rs` (`reference_of`, `arrange`, `gaps`, `apply_verdicts`),
  `tracks/audio/tests/choices.rs`

**Interfaces:**
- Produces: `pub fn reference(title: &Title, work: &Wanted, facts: &AudioFacts<'_>, answers: &Answers) -> Option<u32>`,
  which plan 4 calls before anything is measured. It ranks, as `rank_and_order` does, the tracks that the disc's flags,
  TheDiscDB and the user do not mark, that are no simpler copy and that the user did not drop, and those the user said
  "keep" to; it gives the first one in the film's own language, kept or not, else the first in a chosen language. Never
  one without a language. It reads neither checksums nor verdicts nor the menu, so it gives the same track before and
  after the measuring. Behind it stands the private `reference_without(.., without: &[u32])`, which leaves out the
  streams given: MR-4 compares its two values, without and with the menu's candidates.
- `AudioDecision.reference` is this value. With `before_choices` it is today's `reference_of` over the arrangement,
  which can differ when a disc holds one track twice.

What is asked, when `before_choices` is false (the design, 9.3):

| Reason | Raised when |
|---|---|
| `commentary_detected` | a kept, suspected track, while `commentaries` is `leave_out` |
| `audio_reference_unclear` | as today's three causes, and one of: `commentaries` is `leave_out`, `sound_tracks` is `first`, the reference is in a language that is not kept (KP1-R10). A verdict counts here only on a track without a `kind` that stays before `first` picks, and the other two causes only when there is such a verdict |
| `no_wanted_audio` | no programme sound is kept. A track without a language does not count when a programme track was left out for its language |
| `original_language_missing` | the own language is known and chosen, and no programme sound in it is kept; for an English film KP1-R8 |

"Suspected" and "noted" are only said of a track without a `kind` that the user did not say "keep" to. "Programme sound"
is a track without a `kind` that is not suspected. So a track the user kept always counts, and a kept audio description
with a commentary's verdict is not asked about.

- [ ] **Step 1: Write the failing tests:**
  - `today_s_reference_stays`: `decide_audio(.., &today()).reference` is `Some(1)` for `verdict_title()`, `menu_title()`
    and `office_title_1()` with `twin_md5()`, None for `no_language_title()`; and `Some(2)` for an English film with
    `dd("fra", "6", "640 Kb/s")` (1), `dd("eng", "6", "640 Kb/s")` (2) with the same checksum as 1, and `dd("eng", "2",
    "224 Kb/s")` (3).
  - `the_reference_is_the_same_before_and_after_the_measuring`: that last title and `office_title_1()` with chosen
    answers: `reference()` is the same with and without checksums, verdicts and a menu's roles.
  - `the_reference_is_the_film_s_own_language_also_when_it_is_left_out`: a Spanish film with `truehd("spa", "6")` (1)
    and `dd("deu", "6", "640 Kb/s")` (2), `List([deu])`: kept `[2]`, reference `Some(1)`.
  - `one_for_each_language_keeps_the_one_that_plays_first`: `verdict_title()`, `First`: kept `[1]`, 2 and 3 are
    `NotFirst`. With `spa` tracks beside them, one of each language.
  - `one_for_each_language_leaves_special_and_nameless_tracks_alone`: `First`, commentaries kept, a flagged commentary
    and a track without a language: both stay.
  - `a_suspected_track_is_not_the_first_one`: `First`, commentaries left out, two English tracks of which the higher
    ranked has the verdict `Commentary` against a Spanish reference: the other one is kept, the suspected one is
    `NotFirst`, and nothing is asked. With commentaries kept, both stay.
  - `a_suspected_track_that_is_alone_in_its_language_is_asked_about`: the same with one English track: kept,
    `[CommentaryDetected]`; with commentaries kept, no reason and a `PossibleCommentary` note on it.
  - `a_lone_commentary_is_not_filed_as_the_film_s_sound`: a Spanish film, `List([eng])`, a Spanish track (1) and one
    English track (2) with `CommentaryCrossLanguage` against 1: reviews `[NoWantedAudio, CommentaryDetected]`; with
    commentaries kept `[NoWantedAudio]`.
  - `a_keeper_of_everything_is_asked_nothing_about_measures`: `everything()` with `ReferenceUnclear`, with
    `veto_holds`, and with verdicts measured against another track: no review.
  - `an_unknown_own_language_adds_nothing_and_the_job_asks` (Review Focus 2): `List([own])`, original None, one
    English track: kept none, `[NoWantedAudio]`.
  - `an_english_film_with_only_a_german_track_misses_its_language`: `List([own, deu])`, original `en`, a German track:
    `[OriginalLanguageMissing]`; with a track without a language beside it, none.
  - `a_track_the_user_kept_stays_beside_the_first_one` (Review Focus 4).
  - `a_track_the_user_kept_is_not_asked_about_again`: a remembered `Keep` on a track with the verdict `Commentary`, and
    on the only track, which has no language: no review.
  - `a_kept_description_with_a_commentary_s_verdict_is_not_asked_about`: flag 4 kept, commentaries left out: no review.
  - `a_measure_of_marked_tracks_alone_asks_nothing`: `verdict_title()` with flag 1 on 2 and 3, both kept, and
    `sound_tracks: first`: no review with `veto_holds`, with `ReferenceUnclear` on both, and with verdicts measured
    against 2. Without the flag on 3: `[AudioReferenceUnclear]` in each of the three cases, though 3 is `NotFirst`.
  - `a_reference_in_a_language_left_out_still_has_to_be_clear`: a Spanish film, `List([deu])`, everything else kept,
    `ReferenceUnclear` on the German track: `[AudioReferenceUnclear]`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline tracks::audio`. Expected: the new ones fail.
- [ ] **Step 3: Implement.** The verdicts count as today only when they were measured against `reference` and no veto
  holds; otherwise no track is suspected. A verdict on a track with a `kind` is not read. `First` picks in each language
  the first programme track that is neither suspected nor noted (`AdPattern`, `NoteAd`, `NoteCommentary`), else the
  first noted one, else the first one. The others are `NotFirst`, but a suspected or noted one stays when its kind's
  answer is `keep`, and one the user kept always stays. The pick is made last: `arrange` runs over all tracks that stay,
  the menu is judged on that (Task 5), then the pick is made and `arrange` runs once more over what it leaves, whose
  notes and reviews count; only `audio_reference_unclear` is judged before the pick. A suspected track that is kept and
  not asked about gets the note `PossibleCommentary`: "the content rule found the commentary pattern on stream 3
  (commentary)", in the brackets the verdict's own spelling. With `before_choices`, `gaps` and `apply_verdicts` run as
  they stand.
- [ ] **Step 4: Run** the same command. Expected: PASS.
- [ ] **Step 5: Commit** `core: one track for each language, and only what can change the file is asked`.

### Task 5: The menu says what a track is, the answer says whether it stays

**Files:**
- Modify: `crates/core/src/tracks/audio.rs` (`decide_audio`'s menu half, `menu_outcomes`, `menu_notes`,
  `MenuOutcome`), `tracks/audio/tests/choices.rs`

**Interfaces:**
- Produces: `MenuOutcome::Marked` (`"marked"`): the stream has the kind the menu names and is kept.

The candidates go through the same guards as today, together (EO-3, EO-5, EO-11, MA-2, MR-4). What passes is then
dropped as `AudioDrop::Menu` when its kind's answer is `leave_out`, and marked when it is `keep`. In the second
arrangement a marked stream is a special track. The two reviews the menu raises, `audio_reference_unclear` for a
disputed or moved reference, follow Task 4's row for that reason; their notes stay in every case. Two things are new
because a reference can now be a track that is left out:

- `menu_outcome` asks for `Reference` before `NotKept`. For today's rules the order makes no difference, since their
  reference is always kept.
- `WouldLeaveNone` can be reached: the only track in a chosen language is a commentary by the menu's word, and the
  reference is in a language left out. The track stays and the job is held with `no_wanted_audio`. When such a track is
  marked and not dropped, Task 4's row raises the same reason.

- [ ] **Step 1: Write the failing tests**, on `menu_title()` and `menu_facts()`:
  - `the_menu_marks_a_commentary_that_is_kept`: commentaries kept, sound for the blind left out: order `[1, 2]`, kind
    of 2 `Commentary`, 3 dropped with `Menu { AudioDescription }`, outcomes `[(2, Marked), (3, Dropped)]`, the only menu
    note is `menu_dropped` on 3.
  - `a_menu_that_disputes_the_reference_marks_nothing` (Review Focus 5): the menu calls 1 and 2 commentaries,
    everything kept: outcomes `[(1, Reference), (2, ReferenceDisputed)]`, no kind, no review, the note
    `menu_reference_conflict` on 1.
  - `a_marked_track_the_flags_name_too_has_one_kind`: flag 1 and the menu's commentary on stream 2, kept: one kind,
    outcome `Marked`.
  - `without_a_reference_the_menu_marks_only_beside_a_known_play_stream`: `no_language_title()` with `menu_play` None
    and with `Some(1)`: `NoReference`, then `Marked` for 2.
  - `a_lone_commentary_by_the_menu_s_word_is_not_filed_as_the_film_s_sound`: a Spanish film, `List([deu])`, Spanish (1)
    and German (2), the menu calls 2 a commentary: commentaries left out: kept `[2]`, `WouldLeaveNone`,
    `[NoWantedAudio]`; commentaries kept: kept `[2]`, `Marked`, `[NoWantedAudio]`.
  - `the_menu_s_word_on_a_reference_that_is_left_out_is_heard`: the same film, the menu calls 1 and 2 commentaries:
    outcomes `[(1, Reference), (2, ReferenceDisputed)]`, `[AudioReferenceUnclear]`.
  - `one_for_each_language_is_picked_after_the_menu`: `menu_title()`, `First`: with commentaries kept 2 stays as a
    commentary beside 1; and with the reference in Spanish and two English tracks of which the menu drops the higher
    ranked one, the other English track is kept.
  - `a_simpler_copy_goes_with_the_track_the_menu_drops`: `office_title_1()` with copies kept, commentaries left out, the
    menu calls 3 a commentary: kept `[1, 2]`, 4 is `Derived`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline tracks::audio`. Expected: the new ones fail.
- [ ] **Step 3: Implement.** Every old menu test passes unchanged.
- [ ] **Step 4: Run** the same command. Expected: PASS.
- [ ] **Step 5: Commit** `core: a menu names a track, and the answer keeps it or leaves it out`.

### Task 6: The flags in the file

**Files:**
- Modify: `crates/core/src/tracks/layout.rs` (`OutputTrack` 16, `layout` 56), `crates/core/src/verify.rs` (`file_flag`,
  `final_differences` 453, `verify_final`), `crates/tools/src/mkvmerge.rs` (`remux_args` 52),
  `crates/fake-tools/tests/layer2.rs` (both literals, 394 and 480, and the values read back at 423)

**Interfaces:**
- Consumes: `AudioTrack.kind`.
- Produces: `OutputTrack.commentary: bool` and `OutputTrack.visual_impaired: bool`, each `#[serde(default,
  skip_serializing_if = "std::ops::Not::not")]`: a sound track of kind `Commentary`, and one of kind
  `AudioDescription`.

- [ ] **Step 1: Write the failing tests:**
  - `layout.rs`, `a_kept_commentary_and_a_description_carry_their_flags`; and a layout without them is written without
    the two keys.
  - `mkvmerge.rs`: `remux_args_write_every_flag_of_each_layout_track` gains `--commentary-flag 1:no` and
    `--visual-impaired-flag 1:no` after `--original-flag` on its sound track and on no other;
    `a_commentary_flag_is_written_and_checked` has `1:yes`.
  - `verify.rs`: `every_flag_difference_is_a_sentence` gains "commentary expected true, file false" and
    "visual_impaired expected true, file false" (the file's `flag_commentary` and `flag_visual_impaired`). A video or
    subtitle track is not compared on them, since `remux_args` does not write them there.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline -- layout verify`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** CI's `layer2` test proves both options with the real program: give the second sound track
  of its layout `commentary: true` and read `flag_commentary` back beside the other flags.
- [ ] **Step 4: Run** the same command, then `CARGO test -p lazymkv-tools --locked --offline mkvmerge`. Expected: PASS.
- [ ] **Step 5: Commit** `core, tools: the file says which track is a commentary and which is for blind viewers`.

### Task 7: The proof, the review, the documents (controller)

**Files:**
- Create: `docs/phase5/what-to-keep.md`
- Modify: the spec (8.6, 8.10, D2, D9, D12, D14), the design (part 9.2's first point: KP1-R1)

- [ ] **Step 1: The recorded answers after the change** (question 2): build `lazymkv-dev` once more, run Task 0's
  loop into `after/`, and compare: `diff -r before after | wc -l` prints 0. A difference is a fault, not a ruling.
  Delete both folders and the `target` folder.
- [ ] **Step 2: The whole-branch review:** one fresh reviewer on opus over the whole diff with this plan's rulings; one
  fix wave in its own commit, and a second look at the fixes.
- [ ] **Step 3: The notes**, in the form of `docs/phase3/failures.md`: what changed, the rulings KP1-R and KP1-E with
  their cost if wrong, and the number of recorded titles compared. The later plans of this set add to the same file.
- [ ] **Step 4: The spec.** 8.6 says that kinds, languages, copies and order follow the answers, and that today's rules
  are one set of them until pull request 3; 8.10 gains the names and the two flags. The rulings D2, D9, D12 and D14 are
  marked "the owner's answers, no longer everybody's rule".
- [ ] **Step 5: Commit** `docs: the sound rules take the answers`.
- [ ] **Step 6: Stop for the owner:** the word to push the branch and open the draft pull request, for CI on three
  systems. Report every KP1-E ruling with its reason.
- [ ] **Step 7: Read CI** on the pushed head and fix what it finds; a new push is asked for again. Then ask for the
  word to mark the pull request ready. The merge is the owner's.

## Not in this plan

- Any way to give an answer: pull request 3. Until then only tests use other answers than today's.
- The words of the review sheet that depend on an answer ("commentary (dropped)"), the refusal to drop every sound
  track, and the marks in remembered files: pull request 3.
- Which tracks are measured, and the measuring itself: pull request 4.
