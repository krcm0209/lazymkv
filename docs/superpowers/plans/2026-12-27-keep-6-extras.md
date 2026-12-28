# What to Keep, 6 of 6: Extras Kept. Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Whoever answers "keep them" gets each making-of film, trailer and deleted scene as a file of its own beside
the film or the show. No extra ever holds the film, asks a question or runs a pass.

**Architecture:** `plan_with` picks the extras last, after the film's titles and the mode, and gives them the new role
`Extra`. The disc phase reads them after the film; what goes wrong on one leaves it out. Probe, the passes and Decide do
not see them. The File step first files the film as today, then each extra by itself: room, remux, verify, a free name.

**Tech Stack:** Rust (the workspace toolchain, `serde`), the stand-ins of `crates/fake-tools`, PowerShell, `ffmpeg`.

**Spec:** `docs/superpowers/specs/2026-12-27-what-to-keep-design.md` ("the design"), 5.3 (rows `extras`), 7, 9.5, 9.7,
12 to 14; `docs/superpowers/specs/2026-10-04-lazymkv-design.md` ("the spec"), 6.2 to 6.4, 7, 8.2 to 8.5, 8.9, 11, 12.

**When:** after pull request 3 of this set. Line numbers are those of main `4b199eef`. PU-5 (one unreadable title;
KP6-R6), PU-7 (library folders; KP6-R8), pull requests 4 and 5 (KP6-R11), phase 4b and the menu runtime's step 3 change
the same engine files: whoever is second merges main first.

## Global Constraints

- Plan 1's Global Constraints (`2026-12-27-keep-1-sound-rules.md`) hold here and go into every subagent's task: the
  command prefix `CARGO`, few local builds, no new crate, signed commits by the controller without any attribution line,
  no private name, a pure `core`, plain documents. To them come:
- Every subagent is given a `model`: sonnet for Tasks 1 and 4, opus for the rest. Scenario values are made up (RP21).
- Nothing is pushed, opened, marked ready, merged, installed or written to a share without the owner's word for it.
- A new text that a user reads (note, evidence, sheet, question) says "movie", not "film" (the app's design, TO-4).
- With extras left out every plan, record, decision and sheet stays byte for byte. An empty new key is left out.
- Rulings made while building are KP6-E1 and so on, in `.superpowers/sdd/2026-12-27-keep-6/progress.md` (git-ignored).

## Questions for the owner

"Yes, as recommended" takes both. The trial (Task 1) needs a word of its own.

1. **The same extra on a second disc.** In TheDiscDB's public data 559 movies and shows have extras on two or more
   discs. In 391 of them two discs share a name, and 1,528 of the 1,827 shared names have the same length too.
   - (a) **It is filed once** (*recommended*). An extra with a name is the same when a file with that name and the same
     length is there. One without a name must have the same length to a tenth of a second and the same tracks. It is
     left out, with a note. Any other extra whose name is taken gets a number: "Gag Reel (2)".
   - (b) Both are kept, the second with a number.
2. **Names in a show's folder.** All seasons of a show share one folder for extras, and many seasons have a "Gag Reel".
   - (a) **The season stands before the name** (*recommended*): "Season 01 - Gag Reel".
   - (b) The name alone, as the design has it: "Gag Reel", and "Gag Reel (2)" for the next season's.

## This plan's rulings

| | Ruling, and what it costs if it is wrong |
|---|---|
| KP6-R1 | **What only repeats the film is no extra.** The design makes every title without an item an extra. Some film discs list up to 409 titles made of the film's own parts, as long as the film, to mislead copying programs. So a title that TheDiscDB does not describe is left out. On a Blu-ray: from 45 minutes on, when plan 2's `shorter` calls it a version or a part of a filed title (its quarter was measured on such titles only); a shorter one, when all its clips are in one filed title; and any that lies whole inside one longer extra. On a DVD: when it is as long as a filed title to 2 seconds, or as long as all episodes that have a number together, to 5%. If wrong: a scene cut unchanged out of the film is missing. |
| KP6-R2 | **No limit on their number.** On 2,652 public film discs KP6-R1 leaves 4 extras at the median and 14 at the ninetieth percentile, with 0.13 and 0.57 of the film's bytes; 46 at most. Each extra is a run of MakeMKV of its own, with its start-up time on top. If wrong: one disc in 100 takes 3 times as long, and its starts besides. |
| KP6-R3 | **Extras are added last in `plan_with`**, after the mode and the film's candidates (T34-R2, T36-R7). A plan without a film or an episode gets none. A title that TheDiscDB or the disc's labels call the film is never one: a version or a language variant that the answers leave out does not come back as an extra. |
| KP6-R4 | **The film is filed first**, by today's steps; then the same File step takes each extra. If wrong: the job holds the place for filing until its last extra is there, so other films wait that long; Plex shows such an extra only after "Refresh Metadata"; and the notification `filed` comes some minutes after the film is there. |
| KP6-R5 | **The film never waits for the room of an extra** (the design, 9.5). The checks that let the film go on count `main_titles` only. Before an extra is ripped, extracted or filed, the room for this one is checked, with what the film still needs there. One that does not fit is left out with a note, and a smaller one after it may still fit. As in every check, the rips of filed jobs go first. If wrong: on a full disk a film comes without some extras. |
| KP6-R6 | **An extra never holds the disc phase.** The film's titles are read first. After them a read error, a drive fault, a second failed check and no room for this one leave out this extra, without a second try. A disc taken out, the licence, a MakeMKV that is too old, the network, and a staging folder that is full or cannot be written leave out this one and all later ones. A lost share and a missing program wait as today: the film needs them too. If wrong: a disc taken out for a moment loses its extras; a new rip brings them. **With PU-5**, in either order: `TitleUnreadable` on an extra leaves it out too, `next_title` takes the film's titles first, `titles_read` counts those alone, and `is_done` counts an extra left out, so there is no `DiscUnfinished` for it. |
| KP6-R7 | **While filing, every failure of an extra leaves it out of this filing**, with a note; a root that does not answer is `ShareLost`. `left_out` in the record means "no rip" and is set in the disc phase alone, so the next filing tries again. Once the film is filed, `cancel` leaves out the extras that are left and the job ends filed; before that it acts as today. A forced stop of the engine leaves none out: `retry` files the rest. |
| KP6-R8 | **Extras stand in the folder the film was filed in**, whatever made its name (`components[0]` of the film's path; PU-7 may find an existing one). With `edition_style` `plex` each cut has its own folder: the first title's. When that folder is gone, no second one is made: the extra is left out. Interviews, music, shorts and scenes go to `Other`. The public pages of Jellyfin and Plex (read 2026-12-27) both name the design's four folders, in a film's, a show's and a season's folder. |
| KP6-R9 | **A film filed again under another name takes its extras with it.** Each is made again at the new place, and the job's own old file is deleted, also when the library holds the extra there already; one the user changed stays, with the note `old_file_kept`. An extra that cannot be made again stays at its old place. |
| KP6-R10 | **An extra has no decision.** `decide.json`, the review reasons and `decision_done` never see one. The disc's remembered file does not hold extras: on a second rip the rule finds them again. |
| KP6-R11 | **No pass reads an extra,** so with pull request 4 it gets no `passes.json`, and with pull request 5 no passes in `TitleWork`. On a show's sheet the user can still call an extra an episode (the design, 5.3). Decide then runs Probe and the passes for it first, with pull request 4 those that are due. |
| KP6-R12 | **The answers gain the word `extra`** (`TitleRole::Extra`), offered only while extras are kept. A title that is suggested as not wanted today is then suggested as an extra, but for one that KP6-R1 calls a repeat, such as a DVD's title with all episodes in a row: it stays `not wanted?`. A film's sheet only says how many extras there are, unless the disc was planned as a show: then the film may be among them, and each has its line. |
| KP6-R13 | **Extras keep their language tags and have no track names.** The first sound track plays, no subtitles show by themselves. The second picture of a 3D title is not in the file (KO-7), nor a track that MakeMKV removed as empty. |
| KP6-R14 | **`filing.json` in the job folder says what this filing has put into the library.** The record cannot: a step's changes to it are written when the step ends, and a stop of the engine loses them. So after a stop among the extras the film would be filed again, and fail when the user has renamed it meanwhile. |

## Where each part is built

| The design says | Task | The test that pins it |
|---|---|---|
| The folder names (9.5) | 1 | the owner's look |
| Which titles, loops, play-alls (5.3, 9.5) | 2 | `every_other_title_of_a_film_s_disc_is_an_extra` |
| After the film's titles, never counted (5.3) | 3 | `extras_come_last_and_change_neither_mode_nor_candidates` |
| Where, name, every track (9.5) | 4 | `an_extra_is_named_by_thediscdb_or_by_its_number` |
| Never holds the film: reading (9.5) | 5 | `an_extra_that_cannot_be_read_is_left_out_and_the_film_is_filed` |
| Never holds the film: disc, licence, room (9.5) | 5 | `a_disc_taken_out_among_the_extras_lets_the_film_go_on`, `an_extra_without_room_is_left_out_and_a_smaller_one_is_ripped` |
| No pass, nothing asked (9.5) | 5 | `the_passes_and_decide_see_the_film_alone` |
| Never holds the film: filing (9.5) | 6 | `an_extra_that_fails_to_remux_leaves_the_film_filed` |
| A short title may be an episode (5.3, 8.5) | 7 | `an_extra_named_an_episode_is_read_and_filed_as_one` |
| The question, "Everything", saying it back (7) | 8 | `the_question_on_extras_is_asked` |
| An update stops nothing (9.7, KO-4) | 8 | `an_installation_from_before_goes_on_without_extras_and_is_told_once` |

## Review Focus

| | What happens | Expected | Task and test |
|---|---|---|---|
| 1 | A film's Blu-ray lists 40 titles made of the film's own parts in another order. | None is an extra. | 2, `a_title_made_of_the_film_s_own_parts_is_no_extra` |
| 2 | The library holds a file with the extra's name that lazymkv did not make. | It is never touched; the extra gets the next number. | 6, `an_extra_never_replaces_a_file_it_finds` |
| 3 | The engine stops among the extras, and the user renames the filed film before it starts again. | Nothing is in the library twice, and the rest of the extras come. | 6, `a_stop_among_the_extras_files_nothing_twice` |
| 4 | The disc is taken out while an extra is read. | The job does not wait for it; the film is filed, and the notes name the extras. | 5, `a_disc_taken_out_among_the_extras_lets_the_film_go_on` |
| 5 | A film is filed under the wrong name with two extras, and the user corrects it. | Film and extras stand in the new folder, and the old folder is gone. | 6, `extras_move_with_a_film_filed_again` |

## File structure

| File | Change |
|---|---|
| `scripts/phase5/make-extras-library.ps1` (new) | the clips of the trial |
| `crates/core/src/plan/extras.rs` (new), `plan/{mod,tv,season}.rs`, `decision.rs`, `remembered.rs` | which titles, the role |
| `crates/core/src/{naming,verify,ipc,record,review}.rs`, `tracks/layout.rs` | names, places, tracks, the note |
| `crates/engine/src/extras.rs` (new), `steps.rs`, `space.rs`, `owner.rs`, `notify.rs` | the engine's side |
| `crates/core/src/{review_doc,review_tv,snapshot,job}.rs`, `keep/`, `crates/ctl/src/{review_cmd/,keep_cmd.rs}` | sheets, question |
| `crates/fake-tools/tests/engine_extras.rs`, `corpus/scenarios/{movie-extras,movie-extras-copy,tv-extras}/` (new) | tests |

### Task 0: Start (controller)

- [ ] **Step 1: The answers** go into the ledger; one that is not recommended is first worked into the plan.
- [ ] **Step 2: The base.** `git fetch origin`, merge `origin/main`, read
  `git diff 4b199eef -- crates/core/src/plan crates/core/src/job.rs crates/engine/src/steps.rs`, and write down which of
  PU-5, PU-7, phase 4b and pull requests 4 and 5 are in. Main's names of parts of pull requests 1 to 3 stand.

### Task 1: The trial on the owner's Jellyfin

- **Files:** Create: `scripts/phase5/make-extras-library.ps1`, on the pattern of `scripts/phase0/make-test-library.ps1`:
  `-Movies` and `-Shows`, both existing folders, and `-Part Main` or `-Part Extras`; clips of 8 seconds made with
  `ffmpeg` on the mini PC's own disk first. `Main` refuses a folder that holds anything. `Extras` refuses when the files
  of `Main` are not there or one of its own is. It never overwrites and deletes nothing in the library.
- [ ] **Step 1: Write the script.** It copies made-up clips to these places. `<film>`, `<show A>` and `<show B>` are a
  film and two shows of TMDb that the owner has not ripped, named as spec 8.9 names them.

```
Main     Movies/<film>/<film> - 2160p.mkv     Movies/<film>/<film> - 1080p.mkv
         Shows/<show A>/Season 01/<S01E01>.mkv     Shows/<show B>/Season 01/<S01E01>.mkv
Extras   Movies/<film>/Featurettes/Making the Movie.mkv     Movies/<film>/Deleted Scenes/The Long Walk.mkv
         Movies/<film>/Trailers/Trailer.mkv     Movies/<film>/Other/Extra 01 (12 min).mkv
         Shows/<show A>/Featurettes/Season 01 - Gag Reel.mkv
         Shows/<show A>/Other/Season 01 Disc 2 - Extra 01 (12 min).mkv
         Shows/<show B>/Season 01/Other/Extra 01 (12 min).mkv
```

- [ ] **Step 2: Commit** `scripts: clips that try the folders of extras on a media server`. **Stop for the owner's
  word** to write these clips into the two test folders of experiment 9, which the owner empties first. Then, as with a
  real disc: run `Main`, ask the owner to let Jellyfin scan the two test libraries, run `Extras`, ask for a second scan.
- [ ] **Step 3: The owner's look,** one question at a time, answered yes or no. The answers go into the notes and, in
  Task 4, into `ExtraKind::folder` and `extra_path`; Tasks 2 and 3 do not wait. The owner lets the clips be deleted.

| The owner looks at | Yes | No |
|---|---|---|
| Is the movie there once, with the two versions 2160p and 1080p and nothing else? | goes on | the folder whose clip shows as a movie or a version is not used; its extras go to `Other`, or to `Featurettes` if it was `Other` |
| Does the movie's page show three extras: "Making the Movie", "The Long Walk", "Extra 01 (12 min)"? | these three folders stand | a kind that is missing goes to `Other`; if `Other` is missing, everything of that kind goes to `Featurettes` |
| Can the movie's trailer be played, among the extras or behind a button of its own? | `Trailers` stands | trailers go to `Other` |
| Does one of the three extras play? | goes on | stop: the owner is asked again before anything is built |
| Does show A's page show its two extras, and no further season or episode? | a show's extras go into the show's folder | when show B or its season shows its own extra, and no further episode, they go into the season's folder; else stop, and the owner decides |

### Task 2: Which titles are extras

- **Files:** Create: `crates/core/src/plan/extras.rs`. Modify: `crates/core/src/plan/mod.rs` (the module only)
- **Consumes:** `kind::{groups, Group}`, `tv::without_play_all`, `discdb::{match_titles, DiscDbRecord, ItemType}`,
  `movie::{parse_label, shorter, Shorter}` (plan 2).
- **Produces:**

```rust
/// The folder an extra goes into: "Featurettes", "Deleted Scenes", "Trailers", "Other". `Copy`, serde snake_case.
pub enum ExtraKind { Featurette, DeletedScene, Trailer, Other }
impl ExtraKind {
    /// Featurette, DeletedScene and Trailer by their own type; every other type and none: Other.
    pub fn of(item: Option<ItemType>) -> ExtraKind;
    pub fn folder(self) -> &'static str;
}
pub struct Extra { pub title: u32, pub kind: ExtraKind, pub name: Option<String> }
/// What is settled before the extras. `numbered` are the episodes of `titles` that have a number. `passed` are titles
/// that are neither: those the user called not wanted, and a show's suggestions without a number.
pub struct Settled<'a> { pub titles: &'a [u32], pub numbered: &'a [u32], pub passed: &'a BTreeSet<u32> }
/// In title order; a sentence for each reason, with the title numbers; titles without sound or with one clip repeated.
pub struct Selected { pub extras: Vec<Extra>, pub evidence: Vec<String>, pub loops: Vec<u32> }
pub fn select(disc: &Disc, record: Option<&DiscDbRecord>, settled: &Settled, minlength_s: u32) -> Selected;
/// Of a show's titles suggested without a number, those that are extras (KP6-R12): `select` without a record, with
/// `numbered` as all that is settled and no shortest length.
pub fn suggested(disc: &Disc, numbered: &[u32], open: &[u32]) -> BTreeSet<u32>;
/// From this length on `shorter` judges a title, 45 minutes.
pub const REPEAT_LONG_S: u32 = 2700;
```

The rules, in this order; a title is described when `match_titles` gives it an item:

| | Rule |
|---|---|
| 1 | Taken are the titles with a length of at least `minlength_s`. One without a sound stream, or with two or more segments that are all the same, goes to `loops`. The chapter test of `is_menu_loop` is not used. |
| 2 | `groups` of them. A group that is a play-all by `without_play_all`, run over all groups, is out. |
| 3 | A group is out, without a sentence, when it holds a title of `settled.titles` or `settled.passed`, one whose item is `MainMovie`, or on a disc with `java_in_use` one whose label `parse_label` reads: a version or a variant. |
| 4 | An undescribed group of a Blu-ray is out when one group with a title of `settled.titles` has it in it: with `REPEAT_LONG_S` or more, when `shorter(group, that one, false)` is `Version` or `PartOfTheFilm`; below that, when all its different segments are among that one's. On a DVD it is out when its length is within 2 seconds of one of `settled.titles`, or within 5% of the sum of all of `settled.numbered`, when these are two or more. |
| 5 | An undescribed group of a Blu-ray is out when all its segments lie in one other group that is still in and longer. |
| 6 | The rest are extras, each by its first described title, else its first; the name is the item's, trimmed, or None. |

- [ ] **Step 1: Write the failing tests** in `extras.rs`, on discs made with `testsupport::scan_text`:

| Test | What it holds |
|---|---|
| `every_other_title_of_a_film_s_disc_is_an_extra` | Film 0; 12, 3 and 50 minutes of other parts: 1, 2 and 3, `Other`. |
| `a_title_made_of_the_film_s_own_parts_is_no_extra` (Review Focus 1) | Film `1,2,3,4,5`; 40 titles as long with the parts in another order, one with `1,9,3`: no extras, one evidence sentence with 41 numbers. As long with `1,6,7,8,9`: an extra. |
| `a_short_title_is_a_repeat_only_when_all_its_parts_are_the_film_s` | The same film and 10 minutes each: `3,4` and `4` are none, `3,9` is an extra. |
| `a_described_title_is_an_extra_also_when_it_shares_a_part` | The item `DeletedScene` "The Long Walk", segments `3,4`. |
| `thediscdb_s_types_give_the_folders` | `Featurette`, `DeletedScene`, `Trailer`, then `Extra`, `Unknown` and `Episode` on a film's disc: the first three folders, then `Other` three times. |
| `a_reel_with_many_chapters_is_an_extra_and_a_loop_is_not` | 300 seconds with 12 chapters is one. No sound, and `7,7,7`: both in `loops`. |
| `a_play_all_and_a_part_of_a_longer_extra_are_none` | Segments `11`, `12` and `11,12`: the two parts. `21,22,23` and `22`: the first. |
| `the_same_title_twice_is_one_extra` | The described one, when one is. |
| `a_dvd_goes_by_length` | `titles` and `numbered` have 1300, 1310 and 1320 seconds, the others 3950, 2620, 1311 and 700: 2620 and 700 are extras. With 1320 not in `numbered`: 3950 and 700. |
| `a_show_s_play_all_is_not_suggested_as_an_extra` | `suggested` on that DVD, `open` is 3950 and 700: 700 alone. |
| `a_version_or_variant_of_the_film_is_no_extra` | A second `MainMovie` item, and `FPL_MainFeature_SPA`, both with parts of their own. |
| `what_the_user_ignored_and_what_is_under_two_minutes_is_no_extra` | A title in `passed`; one of 119 seconds with `minlength_s` 120. |

- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline plan::extras`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** The sentences: "titles 4, 7 and 9 are no extras: they are parts of what is filed", "...
  they are as long as what is filed", "... they play all episodes", "... they are in an extra", "... they are
  play-alls".
- [ ] **Step 4: Run** the same command. Expected: PASS. **Step 5: Commit** `core: which titles of a disc are extras`.

### Task 3: Extras in the plan

- **Files:** Modify: `crates/core/src/plan/mod.rs` (`PlannedRole` 117, `Plan` 215, `plan` 625, `made_again` 718,
  `fallen_back` 799, `answered_title` 862, `assigned_feature` 995, `assigned_entries` 1019, `join_session` 1157,
  `staging_bytes_needed` 1327), `plan/season.rs` 58, `decision.rs` (256, 295, 584, 626, 686, 786), `remembered.rs` 24,
  `review.rs` 126, `ipc.rs` 541
- **Consumes:** Task 2; `Answers::keeps(Key::Extras)` in plan 2's `plan_with(inputs, &answers)`; its `TitleRow`.
- **Produces:**
  - `PlannedRole::Extra { kind: ExtraKind, name: Option<String> }`, written `{"role": "extra", "kind": "trailer"}` with
    the name when there is one; `TitleRole::Extra`; `Note::ExtraLeftOut` (`extra_left_out`)
  - `Plan::extras()` and `Plan::main_titles()`, which is every title but `NotWanted` and `Extra`. `wanted_titles` holds
    both, as it stands, so the extraction takes the extras by itself.
  - `staging_bytes_needed` of a direct plan passes over `Extra` and still counts `NotWanted`, whose title is ripped
  - `extras: bool` as the last parameter of `tv::unmapped`, the one TV rule that needs the answer
  - `Plan.disc_number: Option<i64>`, only with extras: TheDiscDB's `disc_number()` above 0, else `DiscName.disc`
- [ ] **Step 1: Write the failing tests** in `plan/mod.rs` where no other file is named, on the fixtures there:

| Test | What it holds |
|---|---|
| `every_title_row_of_extras_is_kept_when_extras_are` (`keep/titles.rs`) | Where the choice is `Key::Extras`, `plan_with` on the row's disc has the title as `Extra`, but for `UnlikeTheEpisodes` (KP6-R12). |
| `extras_come_last_and_change_neither_mode_nor_candidates` | A film with extras kept and left out: the same mode, the same first titles and keys, the same `staging_bytes_needed`; the extras after them, keys numbered on. |
| `candidates_come_before_extras_when_the_film_is_not_settled` | Three candidates, then the extras; none is both. |
| `a_disc_without_a_film_has_no_extras`, `extras_left_out_change_no_plan` | The second byte for byte. |
| `loops_are_named_in_one_note` | `extra_left_out`: "titles 5 and 9 are no extras: no sound, or one clip repeated". |
| `a_fallback_from_the_copy_keeps_the_extras` | Five candidates, four extras, `fallen_back(.., 2)`: two and four. |
| `a_show_s_repeat_is_still_suggested_as_not_wanted` | A DVD without a map: "title 7 suggested as an extra: smaller picture than the other titles" for one, today's sentence for the play-all; both stay episodes without a number. |
| `an_extra_the_answers_do_not_name_stays_one` | Made again, with the fresh plan's kind and name, else its own. |
| `a_title_left_open_after_a_copy_becomes_an_extra_by_the_rule` | Offered as `NotWanted`, not named, and an extra in the fresh plan. One that is none there stays `NotWanted`. |
| `the_word_extra_makes_one_and_says_nothing_about_film_or_show` | The fresh plan's kind and name, else `Other` without a name; `answered_kind` is None. |
| `an_ignored_title_is_never_an_extra`, `a_title_not_named_is_an_error_while_extras_are_left_out` | The second as today. |
| `remembering_leaves_extras_out` (`decision.rs`) | With and without answers about titles. |
| `an_extra_gives_the_job_no_reason` (`ipc.rs`) | `rip_reviews` of an extra are not in `job_summary`. |

- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline -- plan:: decision:: keep:: ipc::`. Expected: FAIL.
- [ ] **Step 3: Implement.** `plan_with` calls `select` after the widening at 625 and pushes the titles. `fallen_back`
  counts `max` over `main_titles` and appends the extras; its log line counts main titles. Every `match` on the two
  roles gets an arm for it, none a wildcard. `decide` answers an extra as it answers `NotWanted`: Err. `remember` passes
  over extras and the answer `Extra`. `tv::unmapped` asks `suggested` which word a title without a number gets.
- [ ] **Step 4: Run** `CARGO test -p lazymkv-core --locked --offline`: PASS. **Step 5: Commit** `core: plan extras`.

### Task 4: Names, places, tracks

- **Files:** Modify: `crates/core/src/{naming,tracks/layout}.rs`, `verify.rs` (346 and 351 become `pub`)
- **Produces:**

```rust
/// What stands before an extra's name in a show's folder. `disc` is "Disc 2", or "Disc " and eight signs.
pub struct ShowDisc { pub season: Option<u32>, pub disc: String }
/// An extra's file name without its ending. `number` counts the plan's extras without a name, from 1.
pub fn extra_name(name: Option<&str>, number: usize, seconds: Option<u32>, show: Option<&ShowDisc>) -> String;
/// The path in `kind`'s folder beside `main`, the final path of the film or of an episode. `copy` Some(2) adds " (2)".
pub fn extra_path(main: &NamedPath, kind: ExtraKind, name: &str, copy: Option<u32>) -> NamedPath;
/// Every stream of `title` that has a track in `staged.pairs` (KP6-R13), and the title's chapters. MakeMKV leaves out
/// a subtitle stream for forced parts that turns out to be empty, and `remux_args` refuses a stream without a track.
pub fn keep_all(title: &Title, staged: &VerifyReport) -> Layout;
```

- [ ] **Step 1: Write the failing tests:**

| Test | What it holds |
|---|---|
| `an_extra_is_named_by_thediscdb_or_by_its_number` | `Some("Making of: Part 1")` gives "Making of - Part 1"; None, number 1, 741 seconds: "Extra 01 (12 min)"; 750 seconds: "(13 min)"; `Some("???")`: as None. |
| `a_show_s_extra_names_its_season_and_disc` | "Season 01 - Gag Reel"; "Season 01 Disc 2 - Extra 01 (12 min)"; "Season 01 Disc 0a1b2c3d - Extra 01 (12 min)"; without a season "Disc 2 - Extra 01 (12 min)" and "Gag Reel". |
| `an_extra_stands_in_the_film_s_folder` | The root, `[film's folder, "Trailers", "Teaser.mkv"]`; for an episode's path `[show's folder, "Other", ..]` (Task 1's outcome); `copy` Some(2): "Teaser (2).mkv"; 300 letters and `copy` Some(2): at most 255 bytes, ends in " (2).mkv". |
| `an_extra_keeps_every_track_the_rip_has` | Two sound tracks, a simpler copy, four subtitle tracks, of which the third has the pair None, a second picture `MVC`: all but that one and the last in the scan's order, languages kept, names None, only the first picture and the first sound track default, `forced` only on a subtitle track the disc marks as forced only. |

- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline -- naming:: layout::`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** A name goes through `episode_title` (90 characters, the characters of 8.9). Minutes are
  rounded to the nearest. A name that cleans to nothing counts as none.
- [ ] **Step 4: Run** the same command. Expected: PASS. **Step 5: Commit** `core: names and places of extras`.

### Task 5: Extras up to the film's filing

- **Files:** Create: `crates/engine/src/extras.rs`, `crates/fake-tools/tests/engine_extras.rs`,
  `corpus/scenarios/movie-extras/`, `movie-extras-copy/`. Modify: `crates/core/src/record.rs` 144,
  `crates/engine/src/space.rs` (359, 378), `owner.rs` (`commit` 2887, `restart` 1948), `steps.rs` (`staged_titles` 323,
  `has_staged_file` 332, `staged_keys` 343, `extraction_target` 384, `is_done` 523, `run` 1129, `rip_title` 1868,
  `extract_title`, `eject`, `probe` 2825, `extract_subtitle_evidence` 2878, `decide` 3220 and 3232, `remux` 3376,
  `verify_partial` 3451, `file` 3573 and 3580, `delete_partial_file` 4117)
- **Consumes:** Task 3. `job.rs` stays: `Ripping` and `Extracting` take `TitleVerified { last }` after any step.
- **Produces:**

```rust
/// record.rs, TitleRecord: why this extra has no rip; absent when None. `is_done` counts such a title.
pub left_out: Option<String>,
/// space.rs: room on `root` for one extra: `write_bytes_needed(bytes)`, what other jobs were promised there, and
/// `movie`, what this job's film still needs there. With room, the job's promise of `step` there becomes this extra's.
pub(crate) fn extra_check(bytes: u64, movie: u64, step: PromisedStep, root: &str, shares: &dyn ShareConnector,
    promises: &Mutex<Promises>, job: &str) -> SpaceCheck;
/// steps.rs: around the rip, the extraction and their two checks, by the table below.
fn or_left_out(&self, outcome: Outcome) -> Outcome;
/// owner.rs: at the end of `commit` and for each job of `restart`, as `hold_after_copy` is called.
fn extras_without_disc(&mut self, id: &str, actions: &[Action]);
```

| The result on an extra | Left out | `left_out` |
|---|---|---|
| `MediaReadError`; with PU-5 `TitleUnreadable` | it | "it could not be read" |
| `DriveIncapable`, `Unknown` | it | "reading it failed" |
| `TitleVerifyFailed { second: true }` | it | "its file failed the check twice" |
| `SpaceShort` of its own `extra_check` | it | "there was no room for it" |
| `Output` of `OutOfSpace` or `WriteError` | it and all later ones | "its file could not be written" |
| `LicenceMessage`, `Licence`, `NeedsMakeMkvUpdate` | it and all later ones | "MakeMKV needs a new key or a new version" |
| `NeedsNetwork` | it and all later ones | "MakeMKV needs the network" |
| the disc was taken out (`extras_without_disc`) | it and all later ones | "the disc was taken out" |
| every other result | none | the job acts as today |

- [ ] **Step 1: Write the failing tests.** The scenario `movie-extras` is `movie-direct` with four titles and rips: the
  film `00800.mpls`, and extras of 12, 3 and 5 minutes, `00901` to `00903`. Its TheDiscDB answer names title 1 "Making
  the Movie" (`Featurette`) and title 2 "Teaser" (`Trailer`). Title 1 has a subtitle stream for forced parts only (flags
  6144), which its rip log names as empty in an `MSG:4047` line and its file does not hold. `engine_extras.rs` starts it
  with a helper `keeping_extras()`: the harness's answers with `{"keep": {"extras": "keep"}}`.

| Test | What it holds |
|---|---|
| `the_film_s_checks_count_no_extra` (`space.rs`) | `planned_remux_promise` and `staged_bytes`. |
| `an_extra_gets_room_only_beside_what_the_film_needs` (`space.rs`) | 100 free, an extra of 40. The film needs 60: short, no promise changed. It needs 50: ok, 42 promised. Other jobs' promises count, the job's own do not. |
| `the_passes_and_decide_see_the_film_alone` | Four rips, the film's first; ffprobe, the subtitle extraction and the remux ran for the film alone; no `decide.json` in an extra's folder; `Filed`. |
| `an_extra_that_cannot_be_read_is_left_out_and_the_film_is_filed` | The last extra has read errors: one rip of it, one eject, `Filed`, the note "t03-00903: left out: it could not be read". |
| `a_drive_fault_or_a_second_failed_check_leaves_out_that_extra` | The listing for title 2 has no drive line; title 2 fails its check twice (two rips): title 3 is ripped, no reason `verify_failed` on the job. |
| `a_licence_failure_on_an_extra_leaves_out_the_rest` | On title 2: no further start of MakeMKV, never `AwaitingMakeMkv`, two notes, `Filed`. |
| `an_extra_without_room_is_left_out_and_a_smaller_one_is_ripped` | Room for the film and titles 2 and 3, not for title 1: never `AwaitingSpace`; titles 2 and 3 are ripped. |
| `a_share_lost_on_an_extra_waits_as_today` | `AwaitingShare`, then all are ripped. |
| `a_disc_taken_out_among_the_extras_lets_the_film_go_on` (Review Focus 4) | `remove` during the rip of title 1, and a `restart` without the disc there: three notes, no call of the ejector, `Filed`. |
| `what_fails_on_the_film_acts_as_before` | Read errors, the disc taken out, no room, each on the film: the same end as with extras left out. |
| `an_extra_missing_from_the_copy_is_left_out` | `movie-extras-copy`, whose scan lists three titles: `Filed`. |

- [ ] **Step 2: Run** `CARGO test -p lazymkv-engine --locked --offline space::` and
  `CARGO test -p fake-tools --locked --offline --test engine_extras`. Expected: FAIL to compile.
- [ ] **Step 3: Implement the readers.** From `probe` on, every line named above takes `main_titles` in place of
  `wanted_titles`, as do `planned_remux_promise` and `staged_bytes`; `extraction_target` and `is_done` keep the extras.
  `staged_titles` leaves out `Extra` alone: in a direct job a title not wanted is probed as today. `has_staged_file` is
  false for a title that is `left_out`, and `staged_keys` takes no extra.
- [ ] **Step 4: Implement the disc phase.** With PU-5 in, KP6-R6 besides.

| Where | What changes |
|---|---|
| `rip_title`, `extract_title` | For an extra, `extra_check` with `Rip` on the staging root, through `with_room`, before its folder is emptied. `movie` is `planned_remux_promise(plan)` when the library root is on the staging root's volume, else 0. |
| `or_left_out` | Looks at the title the step worked on. For an `Extra` it follows the table: for each one left out an edit sets `left_out` and adds the note `extra_left_out`, "`<key>`: left out: `<left_out>`", and job.log has the same line. The result is `TitleVerified { last }`, `last` when no title is open any more. |
| `extras_without_disc` | Acts on a job in `Ripping` whose `actions` hold `WaitForDisc` and whose open titles are all extras: the same edits go into the job's `edits`, and `TitleVerified { last: true }` is fed. |
| `eject` | Answers `Ejected` without the ejector when a title is `left_out` and `drive_root` is None, so no other disc comes out. |
| `probe` | First empties the staging folder of every extra that is `left_out`: a stopped rip takes no room from the film. What cannot be deleted is a job.log line. |

- [ ] **Step 5: Run** both again. Expected: PASS. **Step 6: Commit** `engine: extras are ripped after the film`.

### Task 6: Filing the extras

- **Files:** Create: `corpus/scenarios/tv-extras/`. Modify: `crates/engine/src/extras.rs`, `steps.rs` (`file` 3564,
  `verify_partial` 3445, `record_filed` 4089, `post_plan` 3125, `leave_out_not_wanted` 3145), `owner.rs` (`step_done`
  3784), `notify.rs` 179
- **Consumes:** Tasks 3 to 5; `place_with`, `is_own`, `one_file`, `settle_earlier`, `settle_not_wanted`,
  `remove_emptied_folders`, `staged_report`, `remux_args`, `verify_final`.
- **Produces:**

```rust
/// `<job>/filing.json` (KP6-R14), by title key. `mtime_unix` 0: this extra is about to be placed. Written whole with
/// `write_atomic`; one that cannot be read counts as absent, with a job.log line.
pub(crate) type Filing = BTreeMap<String, FiledFile>;
/// A file's length, and type, codec and language (`file_language`) of each track in its order.
pub(crate) struct Look { pub seconds: f64, pub tracks: Vec<(String, String, String)> }
/// What stands at a path an extra could take. ThisExtra: the job's own unchanged file of it. OtherOfThisJob: placed in
/// this run, or recorded for another title. Foreign(None): a file or a path that cannot be read.
pub(crate) enum Found { Nothing, ThisExtra, OtherOfThisJob, Foreign(Option<Look>) }
pub(crate) enum Place { Free(NamedPath), SameExtra(NamedPath), NoneFree }
/// The first of `path(None)`, `path(Some(2))` up to `COPY_LABEL_MAX` that holds nothing or this extra. A foreign file
/// that is the same extra ends the search: for one with a name (`named`) the length to 2 seconds, for one without the
/// length to 0.1 second and the same tracks (question 1). `path` is `extra_path`'s; `mine` is the staged file's.
pub(crate) fn place_of(path: &dyn Fn(Option<u32>) -> NamedPath, named: bool, mine: &Look,
    look: &dyn Fn(&NamedPath) -> Found) -> Place;
/// The end of `file`. Err only for a root that does not answer.
fn file_extras(&self, plan: &Plan, filing: Filing, finals: &[(String, String)]) -> Result<(), StepResult>;
```

`file_extras` takes each extra of the plan that is not `left_out`, in plan order, through 1 to 6:

| | What happens |
|---|---|
| `file`, start | It reads `filing.json`. A main title that stands there is not filed again, wherever its file is now: its entry goes to the record as `filed` and `in_library`, and that is all. |
| `file`, end | As today up to `forget_collisions`. Then, for a plan with extras, the main titles' entries are written to `filing.json`, `file_extras` runs, and the step ends in `FileDone`. `verify_partial` deletes `filing.json`, so it never outlives its filing. |
| 1 | A cancel, also one raised in 3 to 5, leaves out this one and all later ones: "it was stopped". From then on edits go through `Outbox::edit`, since `post_edit` refuses them; a file that is placed is still recorded (6). Then `reach` of the staging and the library root; one that does not answer: `ShareLost`. |
| 2 | Its entry in `filing` has a time: the entry goes to the record, next. It has time 0, its path holds a file of that size, and the partial file is gone or is the same file (`one_file`): an earlier run placed it; go on at 6. |
| 3 | `place_of`. `Free` at the path of the job's own unchanged file: nothing to do, next. `SameExtra`: left out, "`<path>` is already there and is the same". `NoneFree`: left out, "every name for it is taken". Both also settle the job's earlier file with `settle_not_wanted`, whose `finals` here hold the path just named too; `filed` and `in_library` are then None. |
| 4 | Room: `extra_check` of the staged file's size with `Remux` on the library root and `movie` 0, through `with_room`. Short: left out, "there was no room for it". |
| 5 | The partial file is deleted, then the remux to it with `keep_all`, then `verify_final`. The entry is written with time 0. The kind's folder is made with `create_dir`, which fails when the film's folder is gone (KP6-R8). `place_with`. On `NotPlaced::Taken` the partial file stays, `place_of` gives the next name and the entry is written again; after the third time: left out, "every name for it was taken". |
| 6 | `record_filed`, `settle_earlier` with the file the record had before, and the entry with its time. |
| A failure in 3 to 6 | When a root does not answer now, `ShareLost`; else this extra is left out with the failure's sentence. |
| Left out here | The note "`<key>`: left out: `<why>`" and a job.log line, never `left_out`. `filed` equals `in_library`, as before. |
| Every end of an extra | Its partial file is deleted, its `Remux` promise is released, and the folder made for it goes again when it is empty (`remove_emptied_folders`). No settle deletes a file at a path of this run, the film's (`finals`) or an extra's. |
| `cancel` (KP6-R7) | `step_done` takes the edits and feeds `FileDone` of a cancelled `File` step that ended in `FileDone`, when the plan has extras and no forced stop runs (`quiet` is None), in place of `cancelled.event`. The replies are as today. |

- [ ] **Step 1: Write the failing tests,** the first in `extras.rs`, the others in `engine_extras.rs`. The scenario
  `tv-extras` is `tv-mapped-season` with two more titles.

| Test | What it holds |
|---|---|
| `a_name_is_free_the_same_or_taken` | Nothing there; this extra; another of this job (next number, whatever its length). With a name: foreign of another length, then nothing (`(2)`), then the same length (`SameExtra` of `(2)`). Without one: 0.5 seconds off, or a track more (next number); 0.05 off with the same tracks (`SameExtra`). Unreadable (next number). All taken. |
| `extras_are_filed_beside_the_film` | `Featurettes/Making the Movie.mkv`, `Trailers/Teaser.mkv` and `Other/Extra 01 (5 min).mkv` in the film's folder; `filed` says today's words for the film and ", with 3 extras". With extras left out: no `filing.json`. |
| `an_extra_that_fails_to_remux_leaves_the_film_filed` | Title 2: the note, no partial file, no folder `Trailers`. |
| `an_extra_without_room_in_the_library_is_left_out` | The film and the two others are filed. |
| `extras_make_no_second_folder_for_a_film_that_was_moved` | The film's folder is renamed at the first extra's remux: three notes, no folder with the old name. |
| `an_extra_never_replaces_a_file_it_finds` (Review Focus 2) | The found file keeps its bytes, the extra is "(2)". |
| `a_name_taken_while_filing_gives_the_next_one` | `file_rename_with` puts a file there once: "(2)", one remux. Three times: left out. |
| `a_second_rip_files_no_extra_twice` | Rip again, the film answered with "keep both": three extras in the library. |
| `a_stop_among_the_extras_files_nothing_twice` (Review Focus 3) | The engine stops in the remux of title 2, the test renames the film's file, `restart`: `Filed`, the film once and under its new name, three extras, `in_library` set for all. |
| `a_share_lost_among_the_extras_goes_on_later` | The same with `AwaitingShare` in place of the stop. |
| `a_stop_after_the_placing_files_no_extra_twice` | A job in `Verified` with an entry of time 0 whose file is there. |
| `a_cancel_among_the_extras_ends_filed` | In the remux of title 2: the `cancel` is answered ok, `Filed`, one extra, two notes. During the film's own filing it fails as today. |
| `a_forced_stop_among_the_extras_loses_none` | After the start and `retry` three extras. |
| `extras_move_with_a_film_filed_again` (Review Focus 5) | The old folder is gone. |
| `an_old_extra_goes_when_the_library_holds_it_already`, `an_old_extra_goes_after_a_stop` | The new folder has "Teaser.mkv" of the same length; an entry of time 0 whose file is there. Each time the job's old file is deleted. |
| `an_episode_and_an_extra_that_change_places_are_both_there` | `tv-extras`, filed again. |
| `a_show_s_extras_stand_in_the_show_s_folder` | `tv-extras`: "Season 01 - Gag Reel" and "Season 01 Disc 1 - Extra 01 (4 min)"; `filed` counts the episodes' files alone, then the extras. |
| `a_held_film_s_extras_wait_with_it` | Nothing in the library while it is held; after the answer all are. |

- [ ] **Step 2: Run** `CARGO test -p fake-tools --locked --offline --test engine_extras`. Expected: the new ones fail.
- [ ] **Step 3: Implement.** `extra_path`'s `main` is the decided path of the plan's first main title. `ShowDisc` has
  the first season number of the plan's episodes, and `Plan.disc_number` or the fingerprint's first eight signs. A
  foreign file's `Look` comes from `mkvmerge -J`, kept as `<key>/found-mkvmerge.json`. `record_filed` returns the
  `FiledFile` it posts. `post_plan` and `leave_out_not_wanted` also clear the decision of a title that became an extra.
  `file_extras` first removes the notes `extra_left_out` that start with a key of this plan and sets them again for each
  `left_out`. With pull request 5 in main, `TitleWork.to_file: bool` marks an extra still to be remuxed in `Verified`.
- [ ] **Step 4: Run** it and `CARGO test -p lazymkv-engine --locked --offline -- space:: extras:: notify::`. Expected:
  PASS. **Step 5: Commit** `engine: extras are filed beside the film`.

### Task 7: The sheets

- **Files:** Modify: `crates/core/src/review_doc.rs` (493, 1001, 1031, 1106, 1167, 1263, 1385, 1826, 1855, 2019),
  `review_tv.rs` (`EACH_TITLE`, `EpisodeLine`, `Stands`, `show_block`, `show_block_after_copy`, `row_parts`,
  `show_rows`, `named_as_shown`), `crates/ctl/src/review_cmd/episodes.rs` 496, `crates/engine/src/steps.rs`
- **Produces:** `ReviewDoc.extras_kept: bool` (the job's answer) and `ReviewDoc.extras: u32` (extras without a line),
  both absent when false or 0; `EpisodeLine.extra: bool` (suggested as an extra, by Task 2's `suggested`) and the sheet
  title's `left_out: Option<String>`, both absent when false or None; the role and answer word `extra`, in `answers`
  only while `extras_kept`; in the engine `probe_titles(&[&PlannedTitle], failed)` and `evidence_of(&[&PlannedTitle])`,
  the bodies of the two steps for a list.

What the sheets say while extras are kept, and only then:

| Where | Words |
|---|---|
| a film's sheet, one line | "3 extras go beside the movie. They need no answer." / "1 extra goes beside the movie. It needs no answer." |
| a show's row, by the plan / suggested / a repeat | `an extra` / `an extra?` and the reason of today / `not wanted?` as today |
| a show's row of one that is `left_out` | `an extra, not copied`, and the reason |
| any word but `extra` or `not wanted` for that one | "title 4 was not copied from the disc: `<left_out>`. Rip the disc again to have it." |
| above the rows | "2 titles look like special features and are suggested as extras." |
| what a line takes | "Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another season   x an extra   n not wanted" |
| after a copy | "Each title:  Enter = as shown, or lazymkv decides where nothing is shown   ..." and the rest as above |

- [ ] **Step 1: Write the failing tests,** in `core` but for the last two rows:

| Test | What it holds |
|---|---|
| `a_film_s_sheet_counts_its_extras_and_asks_nothing_about_them` | No item, no point, no reason of an extra. An answer for one is refused: "title 3 is an extra and takes no answer here". |
| `a_show_s_sheet_has_a_row_for_each_extra` | It stands as `extra`, waits for no answer, takes no number from the suggestions. |
| `a_film_that_turns_out_to_be_a_show_suggests_numbers_for_its_extras` | Plan a film, sheet a show: a title of episode length gets a number, a shorter one stands as `extra`. |
| `a_show_that_turns_out_to_be_a_film_lists_its_extras` | KP6-R12. |
| `a_title_that_looks_like_a_special_feature_is_suggested_as_an_extra`, `a_play_all_stays_not_wanted_on_the_sheet` | The rows' words, and the count above them. |
| `an_extra_that_was_left_out_takes_no_other_role` | `not_extracted` is true for it, also in a direct job; the refusal above. |
| `a_title_left_open_after_a_copy_is_not_called_unwanted`, `without_extras_every_sheet_is_as_before` | `naming_every_title` adds nothing. |
| `enter_and_x_give_extra`, `n_still_gives_not_wanted` (`ctl`) | |
| `an_extra_named_an_episode_is_read_and_filed_as_one` (`engine_extras.rs`) | `tv-direct-unmapped` with a title of 9 minutes that is answered with a number: ffprobe runs once for it, it has a `decide.json` and is filed as the episode. |

- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline review_`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** `title_reasons` is not asked for an `Extra`. In `decide`, after the plan is posted, main
  titles without `<key>/ffprobe-streams.json` go through `probe_titles` and `evidence_of`; a failure: `DecisionFailed`.
- [ ] **Step 4: Run** the core command, `CARGO test -p lazymkv-ctl --locked --offline review_cmd` and the engine test.
  Expected: PASS. **Step 5: Commit** `review: extras on the sheets`.

### Task 8: The question, and what is said after an update

- **Files:** Modify: `crates/core/src/keep/{questions,stored,say_back}.rs`, `crates/core/src/{snapshot,record,job}.rs`,
  `crates/engine/src/{owner,notify}.rs`, `crates/ctl/src/keep_cmd.rs` and the `status` command
- **Consumes:** pull request 3's `questions()`, `NOT_YET`, `SET`, `Question.since` and `.before`,
  `Keep::{open, unasked, answers}`, `Settings::changed`, `new_disc_waits`, `say_back`.
- **Produces:** `NOT_YET` is `[Key::Picture3d]`, `SET` is 2, and the question on extras has the design's texts, the page
  `RestOfDisc` after `cuts`, `since: 2` and `before: Some("leave_out")`. `Keep::news(&self) -> Option<News>` with
  `enum News { Extras, ExtrasByEverything }` and `News::text(self) -> &'static str`. Snapshot: optional
  `keep_news: String`. `DrivesFile.told_questions: Option<u32>` (absent when None): the set last told.
  `NotifyEvent::NewQuestion` (`new_question`), of no job.

| `asked` | `scope` | `extras` | In `open()`, so discs wait | `Answers.extras` | `news()` |
|---|---|---|---|---|---|
| none | `choose` | none | yes | none | none |
| 1 | `choose` | none | no, in `unasked()` | leave out | `Extras` |
| 1 | `everything` | any | no | keep | `ExtrasByEverything` |
| 1 or 2 | `choose` | answered | no | the answer | none |
| none or 2 | `everything` | any | no | keep | none |

`new_disc_waits` gets no line for this, whatever else it asks for by then (`setup_done`): news never makes a disc wait.

| Text | Its words |
|---|---|
| `Extras` | "lazymkv can now keep the extras of a disc: making-of movies, trailers, deleted scenes. Until you say what you want, they are left out as before. Answer with lazymkvctl keep ask." |
| `ExtrasByEverything` | "lazymkv can now keep the extras of a disc. You chose to keep everything, so it keeps them from now on, each as a file of its own. Copying a disc takes longer." |
| `scope`, Everything | "You get every version of the movie that lazymkv finds, every sound track, all subtitles and all extras. Only clips under two minutes are left out. The 3D picture is not kept yet." Its detail counts 15 questions. |
| `say_back`, extras kept | the versions' paragraph ends "You get the extras of a disc, each as a file of its own beside the movie.", and in the last one "extras and" goes: "Not copied at all: the 3D picture. It can be had again only from the disc."; with other versions left out too it stays "They can ...". |

- [ ] **Step 1: Write the failing tests.** In `keep::`: `the_question_on_extras_is_asked` (shown with `choose`, last of
  its page); `an_update_asks_nothing_and_changes_nothing` (the table above, row by row);
  `everything_promises_extras_and_not_3d`; `saying_back_names_the_extras`. The tests of pull request 3 that count 18
  open questions and 14 in the detail say 19 and 15, `engine_keep.rs` too. In `engine_extras.rs`:
  - `an_installation_from_before_goes_on_without_extras_and_is_told_once`: `asked` 1, `extras` null: a disc is filed
    without extras; one `new_question`; `keep_news` in the snapshot; after a restart no second notification and
    `keep_news` still there; after the answer it is gone, and the next disc has its extras.
  - `a_job_from_before_keeps_its_own_answers`: a held job whose `settings.json` has `asked` 1 files as it was planned.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline keep::`. Expected: FAIL.
- [ ] **Step 3: Implement.** `todays_answers()` gains `extras: leave_out` and `asked` 2: no other test hears the news.
  The engine tells at its start and after `settings_set`, when `news()` is there and `told_questions` is below 2, and
  then writes 2. `status` and `keep` show the text as long as it is there. With phase 4b's `words.rs` in main both texts
  are rows of it. `keep ask` asks what `open()` and `unasked()` name.
- [ ] **Step 4: Run** the core command, `CARGO test -p lazymkv-ctl --locked --offline keep` and `--test engine_extras`.
  Expected: PASS. **Step 5: Commit** `keep: the question on extras is asked`.

### Task 9: The review, the documents (controller)

- [ ] **Step 1: The whole-branch review:** a fresh reviewer on opus over the whole diff with these rulings, and over
  each use of `record.titles` in the engine that could take an extra for the film; one fix wave, a second look.
- [ ] **Step 2: The notes,** `docs/phase5/what-to-keep.md`: what changed, the trial, the rulings, their cost if wrong.
- [ ] **Step 3: The spec.** 8.9 gains the folders and names, 8.2 to 8.5 which titles are extras, 6.2 to 6.4 and 10.1
  their place in the pipeline and what leaves one out, 7 their own space check, 11 the word `extra`, 12 the event
  `new_question`; the design's 5.3 and 9.5 gain KP6-R1 and KP6-R4 to KP6-R7. If the problem report (PU-11) is in main,
  it gains rows for `left_out`, the role's `name`, `extra_left_out`, `filing.json` and `told_questions`. Commit
  `docs: extras are kept`. Delete the `target` folder.
- [ ] **Step 4: Stop for the owner:** report every KP6-E ruling with its reason; ask for the word to push the branch and
  open the draft pull request. Read CI, fix, ask again for each push, then to mark it ready.
- [ ] **Step 5: After the merge and an install,** on the owner's word: one film's disc with extras, seen in Jellyfin.
  The time MakeMKV takes to start for each extra goes into the notes (KP6-R2).

## Not in this plan

- A disc of extras alone is held as today. Making an extra the film on a film's sheet. A second try for one left out.
- Folders for interviews, music, shorts and scenes; artwork for extras; the 3D picture (KO-7).
- Renaming filed extras instead of making them again: PU-13, phase 6.
