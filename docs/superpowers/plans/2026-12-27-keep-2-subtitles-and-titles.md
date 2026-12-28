# What to Keep, 2 of 6: the Subtitle and Title Rules Take the Answers. Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Which subtitles a film keeps, how they are named, and which versions are ripped follows plan 1's answers in
place of fixed rules. Nobody can change them yet, so the owner sees no change.

**Architecture:** The subtitle rule says what a track is, as today, and then, by the answers, whether it stays. `plan()`
hands the answers to the film rules, and a new step settles which versions are ripped. A table in `core::keep` names the
choice behind every reason for which a title is left out. **Tech Stack:** Rust (`serde`), GitHub Actions (`ci.yml`).

**Spec:** `docs/superpowers/specs/2026-12-27-what-to-keep-design.md` ("the design"): 5.2, 5.3, 9.2 to 9.4, 9.6, 12 (pull
request 2). Beside it `docs/superpowers/specs/2026-10-04-lazymkv-design.md` ("the spec"): 8.3, 8.4, 8.7 to 8.10, 11.

**When:** after plan 1 is merged; its names (`Answers`, `Key`, `Governs`, `Languages`, `own_language`) are used here.
Phase 4b and the library folders change `decision.rs`, `review.rs` and `review_doc.rs` too; whoever is second merges
main first. Nothing here touches `steps.rs` or `owner.rs`. Line numbers are those of main `4b199eef`.

## Global Constraints

- The Mac's command prefix, written `CARGO` below: `env RUSTUP_AUTO_INSTALL=0 CARGO_INCREMENTAL=0
  CARGO_PROFILE_DEV_DEBUG=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`.
  Every run adds `--locked --offline`. Never shorten it.
- Few local builds (the owner, 2026-12-27): only the crate a task changes, with a test filter, never `--workspace`. The
  rest, clippy and rustfmt are CI's. One `target` folder, never shared, deleted when the work waits for the owner.
- No new crate: `Cargo.lock` does not change. The protocol stays at `v` 1. `core` stays pure (RP19).
- Commits are signed through the global git config as it stands, with no attribution line of any kind, never with
  `--no-gpg-sign` or `--no-verify`. The controller commits, one commit per task; an implementer never does. After each:
  `git log -1 --format='%G? %an <%ae> %cn <%ce>%n%B'` shows `G` and the owner's noreply identity.
- Nothing is pushed, opened, marked ready, merged or installed without the owner's word for that one thing. Every
  subagent is given a `model`: sonnet for Tasks 1 and 5, opus for the rest and for the reviews.
- The repository is public: no title of the owner's discs, job ID, fingerprint, host, share, path or user name.
  `scripts/phase0/check-names.sh` exits 0 before every commit.
- With `Answers::before_choices`, every plan and decision document stays byte for byte; an empty new key is left out.
- A new text that a user reads (note, evidence, sheet) says "movie", not "film" (the app's design, TO-4). Old ones stay.
- Documents: plain short sentences, no long dashes, at most 120 columns, no Mermaid. Rulings made while building are
  KP2-E1 and so on, in `.superpowers/sdd/2026-12-27-keep-2/progress.md` (git-ignored).

## Questions for the owner

"Yes, as recommended" takes both. The proof on the owner's recordings follows the answer to plan 1's question 2.

1. **Several subtitle tracks of one language that nothing on the disc explains.** For German, say, lazymkv cannot tell
   the ordinary track from a commentary, so it keeps them all.
   - (a) **All are named "German"** (*recommended*): the name says only what lazymkv knows.
   - (b) "German 1", "German 2".
2. **Long titles that do not look like another version,** on a Blu-ray whose film no database knows, when every version
   is wanted. One kind is a single clip of the longest title, which plays it whole and more (5 on your recorded discs);
   the other shares no clip with it (10 on yours). On other discs TheDiscDB calls 2 of 52 and 44 of 441 the film.
   - (a) **Left out, with a note, never asked about** (*recommended*).
   - (b) Asked about like a version. Most such questions would be about extras.

## This plan's rulings

- **KP2-R1. A shorter title is another version** when it plays at least two different clips and at least a quarter of
  them are in the longest title too. A title of one clip that the longest title plays too is a part of the film. Every
  other one counts as an extra, though it may be a film: the table below has 44 such beside 330 extras, and clips cannot
  tell them apart. With every version wanted both kinds get a note (question 2). Only a disc whose film neither
  TheDiscDB nor a label names is searched. If wrong: a version is left out unasked.
- **KP2-R2. A version found by structure counts for `direct_candidates_max`** as a rival does, so a film with four is
  copied whole. More versions than that setting (4 where it is 0, which only says "copy") are decoys: none is planned,
  one note gives their number, and lazymkv asks, unless "the longest" is wanted. They do not count in the checks of the
  running time. If wrong: a version is missed.
- **KP2-R3. The user's answer for this disc counts for every subtitle track,** also in a language that was not chosen,
  as for sound (KP1-R4); with `before_choices` such an answer is ignored, as today. "Commentary" only says what a track
  is, so there the language still counts. Plan 3 must read an entry for a subtitle that is not English, in a remembered
  file without marks, as the rules' own: today's `remember` writes "drop" for each. If wrong: a second rip lacks them.
- **KP2-R4. In other languages only marks speak** (KO-2). A track without a mark stays, as `Regular`, `decided_by`
  "no_mark". No review is raised for it. The case and the confidence speak of English only. If wrong: the unmarked track
  beside a marked SDH one was a commentary, and "only the ordinary ones" leaves that language without its dialogue.
- **KP2-R5. "Commentary" or "Other".** A kept special track is called a commentary when the DVD's flag, TheDiscDB, the
  text reading or the user says so. Timing alone does not, so that track is "English (Other)" until the user says so.
- **KP2-R6. One new note, `title_left_out`,** for a version, variant or long title left out. It never holds a job.
- **KP2-R7. Versions are settled after the film is identified,** since the checks of the running time (the spec, 8.1 and
  8.3 rule 4) need them all, also one that is left out. The TV rules get no parameter before pull request 6.
- **KP2-R8. The names of languages** are those of the Library of Congress's public list of ISO 639-2 codes, copied into
  `core::lang`, which the app links too. If wrong: a language has an odd name, and one row changes.
- **KP2-R9. The word "commentary" for a subtitle** changes stored answers and remembered files, not plans and decisions.
  If wrong: an older build put back refuses such a file.
- **KP2-R10. TheDiscDB's main movies are versions of one film** when each one's item title holds the film's title and,
  beside it, nothing or one of the words Cut, Version, Edition, Theatrical, Extended, Unrated, Uncut (in any case). Else
  lazymkv asks: the disc may hold two films. Of 228 public discs with two or more main movies 106 pass; 57 have one
  without the film's title, mostly a second film, and 65 one with other words. If wrong: an odd name is asked about.

## The measurement

Made on 2026-12-27 with a throwaway script, over TheDiscDB's records of 2,150 Blu-ray and Ultra HD discs with a known
film: the titles of 45 minutes or more that are over 10% shorter than the longest one and play other clips.

| TheDiscDB calls the title | no clip in common | several clips, some in common | one clip, also in the longest |
|---|---|---|---|
| the film | 44 (41 discs) | 20 (19 discs) | 2 (2 discs) |
| an extra, a trailer or the like | 330 (285 discs) | 0 | 0 |
| nothing | 67 (46 discs) | 296 (7 discs, 289 of them on two) | 50 (41 discs) |

No share lies between none and one third, so a limit of one quarter takes every title that shares several clips, and no
extra. The 44 films that share nothing are missed. Of the owner's 20 recorded discs of these kinds, 9 have such a title:
10 titles share nothing and 5 are one clip of the longest, so none would be asked about.

## Where each part is built

| The design says | Task | The test that pins it |
|---|---|---|
| Every reason names its choice (5.2) | 2 | `every_subtitle_reason_names_its_choice_or_says_why_not` |
| Other languages, and what a track is called (9.2) | 1, 3 | `a_language_nobody_measured_loses_only_marked_tracks` |
| Special and further tracks, last (9.4) | 3 | `special_and_further_tracks_stand_last_with_their_names` |
| `subtitle_ambiguous` (9.3) | 3 | `a_doubt_is_asked_only_when_the_kinds_are_treated_differently` |
| The default subtitle (9.2) | 3 | `the_default_subtitle_follows_the_language_of_the_sound` |
| The word "commentary"; review in any chosen language | 4 | `an_answer_counts_in_every_language` |
| The rows of 5.3, on made-up discs | 5 | `every_title_row_leaves_its_title_out` |
| `_Narrative`, a cut's languages (9.4) | 6 | `a_narrative_variant_with_every_track_takes_the_cut_s_place`, `a_cut_s_language_is_taken_under_thediscdb_too` |
| Versions (9.6, 9.3) | 7 | `longest_and_cinema_settle_only_named_versions`, `cinema_goes_by_names` |
| Nothing changes for today's rules (13) | 2 to 7 | the tests of today, and Task 8's comparison |

## Review Focus

1. English and German, "only the ordinary ones"; German tracks: a plain one, one that TheDiscDB calls SDH, an empty one.
   Expected: kept, `NotThatKind`, `NoEvents`. Task 3, `a_language_nobody_measured_loses_only_marked_tracks`.
2. Two full English tracks whose timing neither agrees nor differs, everything kept: nothing is asked. Task 3,
   `a_doubt_that_changes_nothing_does_not_lower_the_confidence`.
3. No subtitles wanted, a track without a language: none is kept. Task 3, `no_subtitles_means_no_nameless_one_either`.
4. "The longest", two films on one disc: lazymkv asks. Task 7, `two_movies_on_one_disc_are_asked_about`.
5. Two English subtitle tracks that nobody counted, everything kept: lazymkv asks. Task 3, row 4 of the doubts.

## File structure

| File (in `crates/core/src` where no crate is named) | Change |
|---|---|
| `lang.rs`, `keep/languages.rs` | the names of languages; `of_subtitles`, `covers` |
| `tracks/{mod,subtitle,layout}.rs`, `tracks/subtitle/tests/choices.rs` (new) | roles, names, the rule, the order, the default |
| `remembered.rs`, `decision.rs`, `review_doc.rs`, `review.rs` | the word "commentary", the sheet, the note |
| `keep/titles.rs` (new), `plan/tv.rs` | the table of title rows, `LeftOut::choice` |
| `plan/movie.rs`, `plan/movie/tests/choices.rs` (new), `plan/mod.rs` | the film rules |
| `subtitle/labels/row14.rs`; tests: `review_tv.rs` 2979, `review_doc.rs` 2581 and 2628, `crates/dev/src/cmd/sheet.rs` 443 and 502 | the calls; `commentary: false` in the literals at 2979, 2581, 443; `layout(` at 2628, 502 |

---

### Task 0: Start (controller)

- [ ] **Step 1: The answers** go into the ledger. Another one than recommended is first worked into the plan.
- [ ] **Step 2: The base.** `git fetch origin`; stop if plan 1 is not in `origin/main`; merge that. Write to the ledger
  what moved in the files above since `4b199eef`.
- [ ] **Step 3: The recorded answers before the change**, if plan 1's question 2 was answered (a): plan 1's Task 0, step
  3, into `.superpowers/sdd/2026-12-27-keep-2/before/`. Made-up answers: "commentary" and "forced", but for one.

### Task 1: The names of the languages, and the languages of the subtitles

**Files.** Modify `crates/core/src/lang.rs`, `crates/core/src/keep/languages.rs`.

**Interfaces.** Produces:
- `pub const LANGUAGE_NAMES: &[(&str, &str)]`: each language of `ISO639` by its code as `norm_lang` gives it, in the
  order of the codes, and `pub fn language_name(code: &str) -> Option<&'static str>`: "German" for `deu` and `GER`.
- `Languages::of_subtitles(answers: &Answers, work: &Wanted) -> Languages`: `subtitle_languages`, with the language of
  `first_subtitles` first when it is among them. It holds nothing for `SubtitleLanguages::None`.
- `Language::covers(&self, code: &str, work: &Wanted) -> bool`: `Own` stands for `own_language(work)`.

- [ ] **Step 1: Write the failing tests.** In `lang.rs`: `every_language_of_the_table_has_one_name` (`norm_lang` over
  all codes of `ISO639` gives exactly the first fields: 188, none twice, no name empty) and
  `a_language_is_named_by_either_code` (`fra` French, `nld` and `dut` Dutch, `zho` and `chi` Chinese, `yue` Cantonese,
  `ell` Greek, `nob` Norwegian Bokmål; `und`, `mul`, `""` and `qqq` None). In `keep/languages.rs`:
  - `the_default_subtitle_s_language_stands_first`: `List([eng, deu])`, first `deu`: `deu` 0, `eng` 1, `fra` None; and
    `today_s_subtitles_are_english`: a Spanish film: `EN` 0, `spa` None. No subtitles: `eng` None.
  - `own_covers_the_film_s_language`: `spa` for a Spanish film, `eng` for an English one, nothing while unknown.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline -- lang keep::`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** A name is the list's first one, up to a semicolon and without what stands in brackets, but
  for `ell` Greek, `nob` Norwegian Bokmål, `nno` Norwegian Nynorsk, `gla` Scottish Gaelic, `pan` Punjabi, `pus` Pashto,
  `oci` Occitan, `bih` Bihari, `mol` Moldavian, `fil` Filipino, and for two that the list lacks: `yue` Cantonese and
  `hbs` Serbo-Croatian. The doc comment names the list.
- [ ] **Step 4: Run** the same command. Expected: PASS. **Commit** `core: subtitle languages, and their names`.

### Task 2: The subtitle rule takes the answers, and nothing changes

**Files.** Modify `crates/core/src/tracks/subtitle.rs` (`SubtitleDrop` 59, `SubtitleTrack` 484, `track` 655,
`decide_subtitles` 713), `tracks/subtitle/tests.rs`, `tracks/mod.rs`, `tracks/layout.rs` 56, `decision.rs` 287,
`review_doc.rs` 805 and 826, `subtitle/labels/row14.rs` 556, and the literals that the file structure names. Create
`crates/core/src/tracks/subtitle/tests/choices.rs`, declared as `mod choices;` at the end of `tests.rs`. The helpers it
takes from `super::roles` are private there and become `pub(super)`: `bluray`, `dvd`, `facts`, `times`,
`regular_events`, `sdh_events`, `between_events`, `kept_roles`, `described_second`.

**Interfaces.** Produces:
- `decide_subtitles(title: &Title, work: &Wanted, facts: &SubtitleFacts<'_>, answers: &Answers, settings: &Settings) ->
  SubtitleDecision` (the settings still hold the limits of the timing) and `layout(title: &Title, work: &Wanted, audio:
  &AudioDecision, subtitles: &SubtitleDecision, answers: &Answers) -> Layout`
- `SubtitleRole::Special` ("special") and `::Further` ("further"), after `Sdh`; `ALL` holds five.
- `tracks::subtitle_name(language: Option<&str>, role: SubtitleRole, commentary: bool) -> String`, in place of
  `SubtitleRole::name`: "German", "German (SDH)", "German (Forced)", "German (Commentary)" for `Special` with
  `commentary`, else "German (Other)", as for `Further`. A code without a name is written as the disc has it; None gives
  "Unknown language". For today's rules every caller passes `Some("eng")`.
- `SubtitleTrack.commentary: bool` (KP2-R5), `#[serde(default, skip_serializing_if = "std::ops::Not::not")]`
- `SubtitleDrop::NotThatKind`, `::PartsOnly`, `::SaidCommentary`, and `SubtitleDrop::choice(&self) -> Governs`

- [ ] **Step 1: Write the failing tests.** In `tests/choices.rs`,
  `every_subtitle_reason_names_its_choice_or_says_why_not`: a list of every reason with the one key that the design's
  table 5.2 gives it, `SaidCommentary` with `SpecialSubtitles`; `DerivedForcedOnlyEmpty`, `NoEvents`, `Remembered` and
  `Reviewed` give a `Fact` that is not empty. In `tracks/mod.rs`, `a_track_is_named_by_its_language_and_its_kind` holds
  the names above. The tests of the spellings of roles and reasons gain the new ones.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline tracks::`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** `choice()` is a `match` without a wildcard. `decide` in `decision.rs` keeps plan 1's one
  line that makes the answers and hands the value to all three calls. `row14.rs` has no film at hand and passes
  `&wanted_languages(None)` and `&Answers::before_choices(settings)`. In `review_doc.rs` the new reasons read:
  - `NotThatKind`: "dropped: you keep one kind of subtitles for each language, and this is the other"
  - `PartsOnly`: "dropped: it covers only the parts in another language, and you leave those out"
  - `SaidCommentary`: "dropped: you said it is a commentary, and special subtitles are left out"

  In the old tests only the calls change, through a helper that passes `wanted_languages(None)` and `before_choices` of
  the test's settings; `today()` is that of the defaults. No old expected value changes, `SubtitleRole::ALL` aside.
- [ ] **Step 4: Run** `CARGO test -p lazymkv-core --locked --offline`, then
  `CARGO test -p lazymkv-dev --locked --offline --no-run`, for `sheet.rs`. PASS. **Commit**
  `core: subtitles read the answers`.

### Task 3: Kinds, languages, names, what is asked, and the default

**Files.** Modify `crates/core/src/tracks/subtitle.rs` (`decide_subtitles`), `tracks/layout.rs` (the sort in `layout`,
`default_subtitle` 104, `default_audio_is_english` 126), `tracks/subtitle/tests/choices.rs`.

**Interfaces.** Produces:
- `pub(crate) fn place_of(title: &Title, languages: &Languages, track: &SubtitleTrack) -> (bool, usize, SubtitleRole)`:
  special or further, the language's place, the role. `decide_subtitles` sorts by it and then by stream, `layout` by it
  alone (a stable sort). The places: the chosen languages in their order; then a language not chosen, whose track the
  user's word keeps (Task 4); then nameless tracks, which have English's place when that is chosen.
- `default_subtitle(title: &Title, work: &Wanted, default_sound: Option<&str>, subtitles: &SubtitleDecision, answers:
  &Answers) -> Option<u32>`; `default_sound` is the language of the default sound track.

**First, what a track is.** *Judged* are English tracks and those without a language, when English is chosen: today's
8.7 runs over them unchanged. *Marked only* is every other track of a chosen language, and nameless ones when English is
not chosen but other subtitles are. Their counts and text are not read. Per language, what fits first:

1. MakeMKV removed it: `DerivedForcedOnlyEmpty` for one made from another track, else `NoEvents`.
2. A DVD's flag 1 or 2, or TheDiscDB's commentary without dialogue or SDH: special, and a commentary.
3. Flags 4096 and 2048 (made from another track), or 4096 alone: for the parts in another language. The first one made
   from another track is it, else the first flagged one. The rest are further ones.
4. TheDiscDB's SDH, or the closed captions: for the deaf. Beside TheDiscDB's SDH the captions are a further one.
5. Everything else is `Regular` by "no_mark". For 2 to 4 `decided_by` is "flag", "description" or "closed_captions".

All other tracks are `OtherLanguage`; when no subtitles are wanted, that is every track.

**Then, whether it stays:**

| What it is | Stays when | Role | Else |
|---|---|---|---|
| empty | never | | the same reason |
| comments (`DirectorsComments`), or outside the dialogue | `special_subtitles` is `Keep` | `Special` | the same reason |
| for the parts in another language | `foreign_parts` is `Keep` | `Forced`, the one picked | `PartsOnly` |
| the same, not picked; and every other reason of `further_subtitles` | `further_subtitles` is `Keep` | `Further` | the same reason |
| for the deaf, beside an ordinary one of its language | not `Ordinary` | `Sdh` | `NotThatKind` |
| ordinary, beside one for the deaf of its language | not `ForDeaf` | `Regular` | `NotThatKind` |

One that is not picked needs both its rows, and the first that fails gives the reason. Every judged track counts as
English. In the last row a marked-only track is ordinary only when TheDiscDB calls it dialogue; a "no_mark" one stays,
and so does a judged one that 8.7 keeps in doubt (`unconfirmed`). A special or further track is never flagged forced,
and flagged for the hard of hearing only as closed captions. `partial_subtitle_dropped` is noted only of a dropped one.

**What is asked.** `subtitle_ambiguous` is raised if the answers keep some kinds in doubt and drop others (today
always).

| The doubt | The kinds in doubt |
|---|---|
| two full tracks neither alike nor different; no dialogue picked | regular, SDH, special, further |
| more than two tracks of the same dialogue | regular, SDH, further |
| two dialogue tracks with equally many lines | regular, SDH |
| no full track, and two or more left to judge | regular, SDH, forced, special, further |
| the text says otherwise | the kind by timing and the kind by the text: its `Drop` is special, its `Keep` every kind |

The fourth row is always asked when a judged track that MakeMKV did not remove has no count: until plan 4 one that
nobody measured looks empty and is dropped as `NoEvents`, so English subtitles could be lost unasked. The text's note
stays in any case. A doubt that is not asked about does not make the case `Ambiguous`: the code's other rows give it,
the last two being `Alignment` (0.85) with two or more full tracks, else `OneFull` (0.90).

**The default** for `first_subtitles: L`, over the kept tracks that `L` covers (for English also nameless ones judged
with it): when the default sound is in L, the forced one; else the first regular one, else the first SDH one. Never a
special or further one. None for `FirstSubtitles::None` and for an unknown own language.

- [ ] **Step 1: Write the failing tests**, with `everything()` and `chosen(edit)` as in plan 1's `choices.rs`:
  - `special_and_further_tracks_stand_last_with_their_names`: English tracks: commentary by timing (1), regular (2), SDH
    (3), a third of the same dialogue (4), and a German one (5). Everything kept, English first: `[2, 3, 5, 1, 4]`, 1
    and 4 "English (Other)". With `today()`: `[2, 3]`, 5 is `OtherLanguage`.
  - `a_commentary_that_is_named_as_one_says_so`: a DVD's flag 1, `described_second`, and the text's `Role::Drop` on a
    track outside the dialogue: `commentary` is true and the name "English (Commentary)".
  - `one_kind_of_dialogue_is_kept_when_the_language_has_both`: `regular_events` and `sdh_events`: `Ordinary` keeps the
    first, `ForDeaf` the second, the other is `NotThatKind`. One that is alone stays either way.
  - `a_language_nobody_measured_loses_only_marked_tracks` (Review Focus 1); with `ForDeaf` both German ones stay.
  - `parts_in_another_language_follow_their_answers`: a German track with flags 6144 and no events is "German (Forced)",
    a second one `DerivedForcedOnlyUnused`, or `Further` if kept; `foreign_parts` left out: both `PartsOnly`.
  - `no_subtitles_means_no_nameless_one_either` (Review Focus 3): all `OtherLanguage`, `NoEnglish`, 0.95. With
    `List([deu])` the nameless one stays, "Unknown language", after "German".
  - `subtitles_follow_the_order_of_the_languages`: first `deu`: German before English, in the layout too.
  - `a_doubt_is_asked_only_when_the_kinds_are_treated_differently`: a title for each row of the table. Nothing is asked
    with `everything()`, but for row 4 (Review Focus 5: two English streams without events): `[SubtitleAmbiguous]`. The
    same with special left out (1 and 5), further left out (2) and `Ordinary` (3, and only then).
  - `a_doubt_that_changes_nothing_does_not_lower_the_confidence` (Review Focus 2): `Alignment`, 0.85.
  - in `layout.rs`, `the_default_subtitle_follows_the_language_of_the_sound`: `first_subtitles` `deu`, German forced,
    regular and SDH tracks beside English ones: German sound gives the forced one, English sound the regular one, and
    without that the SDH one; `FirstSubtitles::None`, an unknown `Own`, and a special German track alone give none.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline tracks::`. Expected: the new ones fail.
- [ ] **Step 3: Implement.** The second step runs after the text comparison and before the user's own answers. The
  doubts are collected with their kinds and judged once, by a private `treated_alike(kinds, answers) -> bool`.
- [ ] **Step 4: Run** the same command. Expected: PASS. **Commit** `core: subtitles follow the answers`.

### Task 4: The word "commentary", and review in every chosen language

**Files.** Modify `crates/core/src/remembered.rs` 94, `tracks/subtitle.rs` (`overrides_of` 1138, the end of
`decide_subtitles`), `decision.rs` (`remember` 743), `review_doc.rs` (`subtitle_kept` 826, `subtitle_items` 920,
`answers_of` 1744, `check` 1976, `SUBTITLE_CHOICES` 2089), `crates/ctl/src/review_cmd/tests.rs`.

**Interfaces.** Produces `SubtitleOverride::Commentary`, stored as `{"action": "commentary"}`. With `before_choices` it
drops as `Drop` does, with `Remembered` or `Reviewed`. Otherwise it is `OtherLanguage` when its language is not chosen,
else `Special` with `commentary` true, or `SaidCommentary`. `Keep { role }` and `Drop` act on every track.

- [ ] **Step 1: Write the failing tests:**
  - `choices.rs`: `the_user_s_word_commentary_is_kept_as_a_word`: each case above, from review and remembered; and
    `an_answer_counts_in_every_language`: `List([eng])` and `Keep { Regular }` on a German track: kept as "German"; with
    `today()` it is `OtherLanguage`. With `List([fra])`, beside a French and a nameless one: French, it, nameless.
  - `decision.rs`, `a_subtitle_called_a_commentary_is_remembered_as_one`: `Commentary` for a dropped track that this
    review or the earlier file called so, and for a kept one with `commentary` true. The others as today.
  - `review_doc.rs`, `a_german_track_can_be_dropped_in_review`: a kept German track is an item, "kept as regular German,
    since nothing on the disc says what it is", and the answer "drop" gives `Drop` for its stream.
  - `review_doc.rs`, `the_word_commentary_is_an_answer_for_a_special_track_not_called_so`: a special track stands as
    "commentary" with `commentary`, else as "special"; a further one as "further". The answer "commentary" gives nothing
    for the first and `Commentary` for the others; `check` takes it. Only the second offers "special" and only the third
    "further" (letter `o`, for which Enter stands).
  - In `answers_become_overrides_and_labels` (core) and the tests of `review_cmd` the expected `Drop` for the word
    "commentary" becomes `Commentary`. The labels stay.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline -- choices remember review`. Expected: FAIL.
- [ ] **Step 3: Implement.** `subtitle_kept` takes the language's name: "forced German", "regular German", "German SDH
  (for the deaf and hard of hearing)", "German commentary" with `commentary`, else "further German subtitles";
  "unknown-language" stands in for a missing name. A judged track counts as English, so today's words stay. `answers_of`
  skips an answer equal to `stands`, so it needs no exception for "special". `SUBTITLE_CHOICES` gains ("o", "special",
  "other") and ("o", "further", "further"), and an item that stands as one of these gets that word in its `answers`
  (`subtitle_items`). `SUBTITLE_ANSWERS`, `track_item` and `choices(kind)` stay: `letter_word` and `asked` show only
  what `answers` holds. An `OtherLanguage` track stays no item.
- [ ] **Step 4: Run** the same command, then `CARGO test -p lazymkv-ctl --locked --offline review_cmd`. Expected: PASS.
  **Commit** `core, ctl: a subtitle called a commentary is stored as one`.

### Task 5: The table of title rows

**Files.** Create `crates/core/src/keep/titles.rs`. Modify `keep/mod.rs`, `plan/tv.rs` 502.

**Interfaces.** Produces `pub enum TitleRow` with `ALL` and `choice(self) -> Governs`;
`LeftOut::choice(&self) -> Governs`, `Extras` for all three. Both are a `match` without a wildcard.

| `TitleRow` | Governs | Its made-up disc, and what the test calls |
|---|---|---|
| `TooShortToList`, `ListedBefore`, `EmptyTrack` | fact | none: MakeMKV lists no such title or track |
| `MenuLoop`, `NoLength` | fact | no sound and one segment eight times; no attribute 9; `candidate_filter` |
| `NotTheMainMovie` | `Extras` | a record with a `MainMovie` and an `Extra`; `by_database` |
| `WithoutLabel` | `Extras` | `FPL_MainFeature` beside a title without a label; `by_labels` |
| `NarrativeVariant` | `SoundForBlind` | the same beside `FPL_MainFeature_Narrative`; `by_labels` |
| `OtherLanguageVariant` | `SoundLanguages` | the same beside `FPL_MainFeature_SPA`; `by_labels` |
| `PlaysOthers` | fact | a play-all of two episodes; `tv::without_play_all` |
| `TooShortForAFilm` | `Extras` | 100 and 30 minutes; `by_structure_as_movie`, as for the next four |
| `ShorterVersion` | `Cuts` | 100 minutes of segments 1, 2, 3, 4 and 80 of 1, 2, 9 |
| `ShorterTitle` | `Extras` | 100 minutes of 1, 2, 3, 4 and 80 of 9 |
| `PartOfTheFilm` | fact | 100 minutes of 1, 2 and 80 of 2 |
| `SamePicture` | fact | two titles of one segment map: the second is among the feature's `siblings` |
| `AnotherCut` | `Cuts` | `FPL_MainFeature` and `_EXT`; `by_labels` keeps both, which is today's answer |
| `UnlikeTheEpisodes` | `Extras` | `LeftOut::choice`, on the disc of `tv.rs`'s test for `LeftOut::Picture` |
| `NotAnEpisode` | `Extras` | a series record with an `Extra`; `tv::by_discdb` |
| `NotOfEpisodeLength` | `Extras` | 40 minutes and 10; `kind::episode_length_groups` |
| `TheUsersWord` | fact | `TitleRole::Ignored` in the overrides; `plan` |
| `AfterTheLimit` | fact | three rivals; `fallen_back(&plan, 2)` |
| `Picture3d` | `Picture3d` | a video stream with "MVC" in its short codec name; `layout` |

- [ ] **Step 1: Write the failing tests** in `keep/titles.rs`: `every_title_row_leaves_its_title_out`: over
  `TitleRow::ALL`, a `match` without a wildcard builds each row's disc and asserts that today's rule leaves the title or
  the stream out (for `AnotherCut`, that both stay; for the three without a disc it holds only the sentence of the
  table); `every_title_row_names_its_choice_or_says_why_not` holds the second column, each fact with a reason that is
  not empty. In `tv.rs`, `a_title_suggested_as_not_wanted_is_an_extra`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline -- keep:: tv::`. Expected: FAIL to compile.
- [ ] **Step 3: Implement**, with `plan::fixtures` and `testsupport::scan_text`. The facts' reasons are the words of the
  design's 5.3, with "movie" for "film"; for `PartOfTheFilm` "one clip of the movie, which its own title plays too".
- [ ] **Step 4: Run** the same command. Expected: PASS. **Commit** `core: each title row names its choice`.

### Task 6: The film rules take the answers: languages and the narrative variant

**Files.** Modify `crates/core/src/plan/mod.rs` (`plan` 313), `plan/movie.rs` (`by_labels`, `coverage` 610,
`by_database`, `movie_plan` 816), `review.rs` 177, `keep/titles.rs` (the calls). Create
`crates/core/src/plan/movie/tests/choices.rs`, declared as `mod choices;` in `movie.rs`'s `mod tests`.

**Interfaces.** Produces:
- `plan(inputs)` is one line, which plan 3 replaces: `plan_with(inputs, &Answers::before_choices(inputs.settings))`. Its
  body moves unchanged to the private `plan_with`, so that a test can give other answers. `answers: &Answers` is the
  last parameter of `movie_plan`, `by_database`, `by_labels`, `by_structure` and `by_structure_as_movie`.
- `coverage(title: &Title, languages: &Languages) -> usize`: how many places of `Languages::of_sound` its sound has.
- `Note::TitleLeftOut` ("title_left_out"), last in `Note::ALL`
- `movie::take_variants(disc: &Disc, found: &mut MoviePlan, work: &Wanted, candidates: &BTreeSet<u32>, answers:
  &Answers)`: first the languages, under `Database` only, then the narrative variant.
- `movie::variant_notes(disc: &Disc, found: &MoviePlan, work: &Wanted, candidates: &BTreeSet<u32>, answers: &Answers) ->
  Vec<Noted>`, added to `found.notes`. With `before_choices` both functions do nothing.
- `MoviePlan.left_out: Vec<(u32, Option<u32>)>`, the versions that an answer leaves out, each with its seconds; empty
  until Task 7. `#[serde(default, skip_serializing_if = "Vec::is_empty")]`; the seven literals in the tests gain it.
- The order in `plan_with`: the second pass over the labels, Task 7's `settle_versions`, `take_variants`,
  `variant_notes`, `runtime_sanity`. The second pass runs as today and also, for other answers, when `of_sound` of the
  known film differs from that of the unknown one. Its sentence then lists `own_language`.

**A cut's languages under TheDiscDB.** `by_database` takes the listed title. So where `disc.java_in_use`, for each
feature of the rule `Database` whose own title has a label: of the candidates whose label names the same cut (`cut_of`),
not narrative, and neither a feature nor in `left_out` (so none that TheDiscDB lists itself), the one with the highest
`coverage` takes its place if that is higher than the feature's; ties among them as in `by_labels`. The listed title
joins the `siblings`, `feature_seconds` follows, `edition` and `theatrical` stay.

- [ ] **Step 1: Write the failing tests** in `movie/tests/choices.rs`, the last two in `plan/mod.rs`:
  - `the_variant_with_the_most_chosen_languages_is_taken`: `FPL_MainFeature` (English, title 1), `_JPN` (English,
    Japanese, 2), `_SPA` (English, Spanish, French, 3): `List([eng, jpn])` takes 2, `Every` 3, `today()` 1. With `Every`
    one `title_left_out`: "title 2, another variant of title 3, has Japanese sound that title 3 lacks".
  - `a_cut_s_language_is_taken_under_thediscdb_too`: a record names title 1 of these as its one main movie:
    `List([eng, jpn])` takes 2, with 1 among its `siblings`; `today()` 1, no note. If it lists 1 and 2, both stay.
  - `a_narrative_variant_with_every_track_takes_the_cut_s_place`: `_Narrative` with the plain title's streams and one
    more: with sound for the blind kept it is the feature and the plain one among its `siblings`, also under a TheDiscDB
    record that names the plain one. Left out: the plain one, without a note.
  - `a_narrative_variant_that_lacks_a_track_stays_out`, with the note "title 2, the variant with audio description,
    lacks a track of title 1, so title 1 is kept".
  - `a_narrative_variant_belongs_to_its_own_cut`: `_UR_Narrative` replaces `_UR` and not the bare one; one without a
    plain title of its cut is ignored, as today.
  - `the_second_pass_runs_when_the_film_s_own_language_adds_one`: `orphanage()`, its Spanish record, `List([own])`:
    title 2, and today's sentence with "(spa)"; and `a_plan_of_today_s_rules_has_no_new_note`, over the discs above and
    a Spanish film with `FPL_MainFeature` (English only) and `_SPA` (Spanish only), which tie: the first, no note.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline -- plan:: keep:: review`. Expected: FAIL to build.
- [ ] **Step 3: Implement.** No old expected value changes. A narrative variant is taken, under either rule, if
  `disc.java_in_use` and the feature's own title has a label: the cut's first narrative title whose `signature_counts`
  hold all of the plain one's. Evidence: "title 2, with audio description, has all tracks of title 1".
- [ ] **Step 4: Run** the same command. Expected: PASS. **Commit** `core: a cut's variant follows the answers`.

### Task 7: Versions

**Files.** Modify `crates/core/src/plan/movie.rs` (`by_structure_as_movie` 647, `runtime_sanity` 791), `plan/mod.rs`
(`RuntimeFacts` 430), `movie/tests/choices.rs`.

**Interfaces.** Produces:
- `pub const VERSION_SHARE_MIN: f64 = 0.25;` and `pub enum Shorter { Version, PartOfTheFilm, Other }`
- `pub fn shorter(group: &Group, longest: &Group, dvd: bool) -> Shorter`, over different segments, each counted once. On
  a DVD `Other`. One segment, the map not cut short by MakeMKV, and the longest plays it: `PartOfTheFilm`. Two or more,
  at least `VERSION_SHARE_MIN` of them in the longest: `Version`. Everything else: `Other`.
- `pub fn settle_versions(disc: &Disc, discdb: Option<&DiscDbRecord>, found: &mut MoviePlan, answers: &Answers)`
- `pub const SAME_LENGTH_S: u32 = 5;` and the private `EDITION_WORDS: [&str; 7]`, those of KP2-R10

`by_structure_as_movie`, when `before_choices` is false, for each kept group below the rival band:

| `shorter` | `cuts` | What happens |
|---|---|---|
| `Version` | `Every` | a further feature, its title from `choose_title` as for a rival; `unnamed_cut`, 0.60 |
| `Version` | `Cinema` | the same, with `multiple_features` in place of `unnamed_cut` |
| `Version` | `Longest` | its chosen title joins `left_out` |
| `Version`, more of them than KP2-R2 allows | any | none is planned or joins `left_out`; one note, "12 shorter titles share clips with title 1, too many to be versions of the movie"; `multiple_features`, 0.60, but not for `Longest` |
| `PartOfTheFilm` | any | left out: "title 3 is one clip of title 1, so it is no version of its own" |
| `Other`, not on a DVD | `Every` | left out: "title 3 is 80 minutes long but shares too few clips with title 1 to be a version, so it counts as an extra" |
| `Other` | else | left out without a word, as today |

The quoted texts are details of `title_left_out`; title 1 is the longest. A version does not join `rivals`; those are
asked about as today (KC-14). It has `edition` None and `theatrical` true, as a rival has, which `movie_entries` makes
false for two or more. `RuntimeFacts.feature_seconds` and `runtime_sanity` read `left_out` beside the features.
`variant_notes` gives each title of `left_out` its note: "title 3 is another version of title 1, and only the longest"
(or "the cinema version") "is kept", and "; its Japanese sound goes with it" for chosen sound that title 1 lacks.

`settle_versions` does nothing for the rule `Structure`, whatever the answer, for `Every`, or for one feature. Else:

- Nothing is settled between main movies of TheDiscDB that KP2-R10 does not call versions of one film.
- `Longest` picks the one with the most `feature_seconds`, if none is within `SAME_LENGTH_S` of it or lacks a length.
- `Cinema` goes by a feature's `edition`, else by its own title's label, where `disc.java_in_use`. The word Theatrical,
  or a bare, `_R` or language label, names the cinema version. It picks the only such feature; without any, the only one
  with neither edition nor label, if all others have another name (an edition, `_UR`, `_EXT`). It becomes `theatrical`.
- Settled: the picked feature alone is left, and the others join `left_out`. `title_ambiguous` goes. TheDiscDB's first
  main movie, picked and without an edition, is `theatrical` again: ruling H2 took that away only beside an unlisted
  cut. `unnamed_cut` goes when the picked one has an edition or is `theatrical`. Without a reason left the confidence is
  the rule's own, 0.98 or 0.90; else it stays.
- Not settled (nothing picked): every version stays, `multiple_features` is added, and the confidence is 0.60.

- [ ] **Step 1: Write the failing tests** in `movie/tests/choices.rs`, the last one in `plan/mod.rs`:
  - `longest_and_cinema_settle_only_named_versions`: `FPL_MainFeature` (100 minutes) and `_EXT` (110): `Longest` leaves
    "Extended Cut", `Cinema` the theatrical one, each at 0.90 with one note and no review; `Every` both. Two structural
    rivals of 100 and 95 minutes: today's reviews for all three answers.
  - `a_named_version_is_settled_under_thediscdb_too`: two main movies, one named as extended: 0.98. A main movie
    labelled `FPL_MainFeature` beside a shorter `_EXT` that is not listed: `Longest` leaves that out, no review, 0.98.
    The same with a main movie without a label or with `_XYZ`: it is `theatrical` again.
  - `cinema_goes_by_names`: TheDiscDB's first main movie without an edition beside an "Extended Cut": the first. An
    unlisted bare cut beside a main movie "Extended Cut": the bare one, `theatrical`, no review. A main movie without a
    label beside an unlisted `_XYZ`: `[MultipleFeatures, UnnamedCut]`, both stay.
  - `two_movies_on_one_disc_are_asked_about` (Review Focus 4): film "Red Door", item titles "Red Door" and "Blue Door",
    or "Red Door" and "Red Door 2": `Longest` gives `[MultipleFeatures]`; with "Red Door (Extended Cut)" it settles.
  - `an_unnamed_version_that_stays_is_still_asked_about`: `_XYZ` (110) and the bare one (100): `Longest` keeps the first
    with `[UnnamedCut]`, 0.60; `Cinema` the second with none, 0.90.
  - `two_versions_of_one_length_are_asked_about` (5 seconds apart; 6 are settled) and
    `cinema_without_a_cinema_version_asks` (`_UR` and `_EXT`): `[MultipleFeatures]`, 0.60, two features.
  - `a_shorter_version_is_found_by_its_clips`: 100 minutes of 1, 2, 3, 4 and 80 of 1, 2, 9: the table's first three
    rows, 0.85 for `Longest`; with `today()` one feature, 0.85, today's evidence and no note.
  - `too_many_versions_are_decoys`: five such titles: one feature, one note with the number 5, `[MultipleFeatures]`; for
    `Longest` the note and 0.85. Four are planned, also with `direct_candidates_max` 0.
  - `a_long_title_with_other_clips_gets_a_note`: 80 minutes of 9: the note only for `Every`, and not on a DVD.
  - `a_version_left_out_names_the_sound_that_goes_with_it`: the 80 minutes have Japanese sound, the 100 do not.
  - `the_share_of_clips_decides`: the longest plays 1 to 20. Of 16 clips 4 in common: `Version`; 3: `Other`. Clips 1, 2,
    3: `Version`, though none is its own. Clip 1: `PartOfTheFilm`; the same with a map cut short: `Other`.
  - `a_dvd_has_no_version_by_structure`, whatever its segments say, and
    `the_running_time_is_checked_with_every_version`: labels of 100 and 130 minutes, TMDb's running time 130, `Cinema`:
    the first is planned, the identity's confidence is that of `Every`. By clips 130 and 100, TMDb 100, `Longest`: the
    same, and no `title_ambiguous`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline -- plan:: keep::`. Expected: the new ones fail.
- [ ] **Step 3: Implement.** No old expected value changes, and Task 5's rows still pass.
- [ ] **Step 4: Run** the same command. Expected: PASS. **Commit** `core: the versions follow the answer`.

### Task 8: The proof, the review, the documents (controller)

**Files.** Modify `docs/phase5/what-to-keep.md`, the spec (as step 3 says), the design (5.3, 9.6).

- [ ] **Step 1: The recorded answers after the change**, if Task 0 made the first half: the same loop into `after/`;
  `diff -r before after | wc -l` prints 0. A difference is a fault, not a ruling. Delete both folders and `target`.
- [ ] **Step 2: The whole-branch review:** a fresh reviewer on opus; one fix wave in its own commit, and a second look.
- [ ] **Step 3: The documents.** The notes gain a part "Subtitles and titles": what changed, the rulings KP2-R and
  KP2-E, the measurement, and the number of recorded titles compared. In the spec, 8.3 and 8.4: variants and versions
  follow the answers, with KP2-R1, R2 and R10; 8.7: which tracks are judged and which go by marks; 8.8: when
  `subtitle_ambiguous` is asked; 8.10: names, roles, the default; 11: the stored word. R4 to R6, D12, D13 and D20 are
  marked "the owner's answers, no longer everybody's rule". The design's 5.3 gains `PartOfTheFilm`, its 9.6 the limit.
  **Commit** `docs: the subtitle and title rules take the answers`.
- [ ] **Step 4: Stop for the owner:** report the KP2-E rulings; ask for the word to push and open the draft pull
  request, for CI. Fix what CI finds. Every push, and marking it ready, is asked for. The merge is the owner's.

## Not in this plan

- Pull request 3: any way to give an answer, the sheet's words that depend on one ("commentary (dropped)"), and who
  decided an entry of a remembered file. Pull request 4: counts and timing in other languages, and a track nobody
  measured told apart from an empty one. Pull request 6, and a small one later: extras and the 3D picture.
