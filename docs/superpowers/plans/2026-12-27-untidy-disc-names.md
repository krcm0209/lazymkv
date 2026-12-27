# Untidy Disc Names (PU-14) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A disc whose own name ends in a format phrase, such as `EXAMPLE FILM - Ultra HD Blu-ray™`, is searched on
TMDb by its film's name.

**Architecture:** One change in `crates/core/src/lookup/name.rs`: `clean`, `tagged` and `is_generic` read the name's
tokens without a trailing format phrase. The search and the plausibility follow by themselves. One small change in
`crates/clients/src/chain.rs` drops a waiting search that no round would ask again (PU14-R7). Part B, the two
suggestions on the sheet, is designed here and waits for the owner's answers.

**Tech Stack:** Rust, `lazymkv-core` only, no new crate.

**Spec:** `docs/superpowers/specs/2026-10-04-lazymkv-design.md`, section 8.1 and PU-14 in section 16.1; finding F15 in
`docs/phase4/acceptance.md`, where the owner ruled on the cleaning (2026-12-25).

## Global Constraints

- "First the cleaning drops a trailing format phrase and its trademark sign." Only a trailing one.
- "Then, as suggestions on the sheet only, the volume label is searched too, and accents and "&" are evened out." A
  result found only by these two never files a disc by itself.
- No name that finds its film today may lose it.
- The repository is public: no title of the owner's discs, job ID, host, path or user name. Test names are made up or
  are from the public corpus.
- Cargo on the Mac, offline, with `LAZYMKV_OCRS_MODELS` and `LAZYMKV_EVIDENCE` set and `--test-threads=2`.
- Commits are signed and carry no attribution line. No live request, push or pull request without the owner's word.

## What the recordings show

- 3 of the 13 disc-name files that the phase 4 notes counted carry a phrase: two times ` - Ultra HD Blu-ray™`, once
  ` - Ultra HD™`. Two of the three were searched during the acceptance runs, with the phrase, and TMDb gave 0 results
  both times.
- MakeMKV's own name for a disc (`CINFO:2`) is the same name with that phrase already gone. So the public scans,
  whose names come from MakeMKV, cannot show how often discs carry it. lazymkv reads the disc's file, not MakeMKV's
  name.
- A dangling ` -` at the end of a query does no harm: a name that ends in ` - Season 1 Disc 2` is searched with it
  today, and TMDb found the show.

## Rulings of this plan

- **PU14-R1. What a phrase is.** The last words of the name, all of them from this list: `Ultra HD` (also `Ultra-HD`
  and `UltraHD`), `4K`, `UHD`, `Blu-ray`, `Bluray`, `BD`, `DVD`; `Disc` straight after a Blu-ray word; and `3D` or
  `S3D` after another word of the list. Each may carry ™ or ® and may stand in brackets. Any case. Disc numbers and
  season markers after the phrase do not count, since cleaning removes them anyway.
- **PU14-R2. When it counts.** Only when it holds a trademark sign. Plain tags (`EXAMPLE_UHD`, `EXAMPLE - 3D`) and
  `Ultra HD` without a sign keep today's rule exactly. Why: a title can end in such words (Piranha 3D; a scenic disc
  named `Fireplace 4K Ultra HD`), and the name with its tags kept (ruling H1) must go on finding it. (The first version
  let `Ultra HD` count without a sign. The review changed that.)
- **PU14-R3. It goes from both forms.** The phrase leaves the cleaned name and the name with its tags kept. Why: with it
  left in the second form, `The Story of Us - Ultra HD™` would find nothing, since cleaning takes the `Us`.
- **PU14-R4. The separators go with it.** A hyphen, a dash, a colon or a bar standing alone before the phrase, or
  between it and a disc number, is removed too. A separator with no phrase stays as today. A phrase starts after the
  last separator, so in `Example 4K - Ultra HD™` the `4K` stays.
- **PU14-R5. `3D` never starts a phrase,** so `PIRANHA 3D Blu-ray™` is still searched as Piranha 3D.
- **PU14-R6. A placeholder with a phrase is still a placeholder.** `UNTITLED - Blu-ray™` is generic and is never
  searched, or it could match a film named Untitled.
- **PU14-R7. A job already searched keeps its answers.** A search that still waits is asked with the new name, or
  dropped when that name has no letter and so is never searched.
- **PU14-R8. A bare year before a phrase stays in the form with the tags,** so `Blade Runner 2049 - Ultra HD™` is
  searched with and without the year, and the longer title wins (ruling H1). (Added by the review.)

## Review Focus

- A title that ends in a region tag before the phrase (`Us - Ultra HD™`, `The Story of Us - Ultra HD™`) finds its
  film.
- A name that is only a phrase (`Ultra HD Blu-ray™`), or a placeholder with one (`UNTITLED - Blu-ray™`), is generic and
  is never searched.
- `Ultra` or `HD` alone at the end of a title stays (`EXAMPLE ULTRA`, `EXAMPLE HD`).
- A phrase in the middle of a name stays (`ULTRA HD EXAMPLE`).
- A year in brackets before the phrase still goes (`Example (2009) - Ultra HD™`). A bare one may be the title's own
  (`Blade Runner 2049 - Ultra HD™`).

Each has its test in Task 1.

---

### Task 1: The cleaning drops a trailing format phrase

**Files:**
- Modify: `crates/core/src/lookup/name.rs` (`clean`, `tagged`, `is_generic`, their docs, the module doc, tests)
- Test: `crates/core/src/lookup/tests.rs` (one identification from the disc's name to step 4)

**Interfaces:**
- Consumes: `tokens`, `pieces`, `markers` and `kept_tokens` of `name.rs`, as they stand.
- Produces, both private: `fn is_format_phrase(tokens: &[String], in_marker: &[bool]) -> bool`, whether the tokens are
  one phrase and nothing else; `fn title_tokens(raw: &str) -> (Vec<String>, bool)`, the tokens without the trailing
  phrase, the separators before it and what follows it, and whether a phrase was dropped. `clean`, `tagged`,
  `is_generic`, `disc_name` and `DiscName` keep their signatures. The season and the disc number are still read from the
  whole name.

- [x] **Step 1: Write the failing tests** in `name.rs`:
  - `a_trailing_format_phrase_is_removed_with_its_sign_and_separator`: each of these cleans to `Example Film`, and
    `tagged` gives the same: `Example Film - Ultra HD Blu-ray™`, `Example Film - Ultra HD™`,
    `Example Film - Blu-ray™`, `Example Film - 4K Ultra HD™`, `Example Film – 4K Ultra HD Blu-ray™`,
    `Example Film (Ultra HD™)`, `Example_Film_ULTRA_HD™`, `Example Film Ultra-HD™`, `Example Film - Blu-ray 3D™`,
    `Example Film - Blu-ray Disc™`, `Example Film - Ultra HD ™`, `Example Film - Blu-ray™ Disc 1`,
    `Example Film - Blu-ray™ - Disc 1`, `Example Film (2009) - Ultra HD™`. `Example Film: Blu-ray®` gives
    `Example Film:`.
  - `a_format_phrase_leaves_the_title_before_it_alone`: `Us - Ultra HD Blu-ray™` cleans to `Us`;
    `The Story of Us - Ultra HD™` has `tagged` `The Story of Us`; `PIRANHA 3D - Blu-ray™` and `PIRANHA 3D Blu-ray™`
    have `tagged` `PIRANHA 3D`, cleaned `PIRANHA`.
  - `a_bare_year_before_a_format_phrase_stays_in_the_name_with_its_tags` (after the review, as are two tests more: one
    in `lookup/tests.rs` for the same case, one in `chain.rs` for the waiting search of PU14-R7).
  - `only_a_trailing_phrase_with_a_trademark_sign_counts`: `EXAMPLE HD`, `EXAMPLE ULTRA`, `ULTRA HD EXAMPLE` and
    `Example™` are unchanged by `clean` and `tagged`; `EXAMPLE - UHD` cleans to `EXAMPLE -` and `EXAMPLE - 3D` has
    `tagged` `EXAMPLE - 3D`, both as today.
  - `a_name_that_is_only_a_format_phrase_is_generic`: `Ultra HD Blu-ray™`, `Blu-ray™` and `ULTRA_HD™` are generic.
  - `a_generic_name_with_a_format_phrase_is_still_generic`: each of `GENERIC_NAMES` with ` - Blu-ray™` or `_ULTRA_HD™`
    is generic; `KNOWING - Blu-ray™` is not.

  In `lookup/tests.rs`: `a_film_whose_name_carries_a_format_phrase_reaches_step_4`: the public corpus's John Wick with
  the phrase on its name is searched once, as `John Wick`, and `identify` ends at step 4 with a confidence of 0.90.
- [x] **Step 2: Run them.** `cargo test -p lazymkv-core --locked --offline lookup:: -- --test-threads=2`. Expected: the
  new tests fail on the phrase left in the name; the rest pass.
- [x] **Step 3: Implement** `is_format_phrase` and `title_tokens`, and let `clean`, `tagged` and `is_generic` read
  `title_tokens` in place of `tokens`.
- [x] **Step 4: Run them again.** Expected: all pass, with no old test changed.
- [x] **Step 5: Commit.** `fix: a trailing format phrase leaves the disc's name before TMDb is searched`

### Task 2: The measurement, the notes and the design's text

**Files:**
- Create: `docs/phase6/untidy-disc-names.md`
- Modify: the design, section 8.1 (the disc's own name; the "Planned" line) and PU-14 in section 16.1;
  `docs/phase4/acceptance.md`, F15 and "What is left for later"

- [x] **Step 1: Measure** with a scratch program that is not committed. Input: every name and volume label of the
  public data's 2782 scans, of `corpus/` and of the private recordings; and each public name again with ten phrases
  added. Compare before and after. Expected: no recorded name changes but the ones that carry a phrase; every name whose
  form equals its title today still does; each name with a phrase added has the forms of the name without it, or the
  exceptions are listed and explained.
- [x] **Step 2: Write** the notes and the design's text from the results.
- [x] **Step 3: Run the whole workspace** as CI's macOS job does. Expected: 0 failed.
- [x] **Step 4: One review** of the whole branch by a fresh reviewer; fix what it finds, tests first.
- [x] **Step 5: Commit**, then ask the owner for the push.

---

## Part B, the two suggestions (waits for the owner)

What it would do. When a disc's name and TheDiscDB leave no film or show, TMDb is asked once more, by the volume label.
What comes back is only listed on the review sheet, marked as found by the label. The identity stays unknown, so the job
is held, and the owner types the number of the right one as today.

What the public data says, on 2782 scans of shows (that data holds no film):

| What is compared with the show's title | Scans it finds |
|---|---|
| The disc's name, as today | 1601 |
| The volume label, where the name finds nothing | 272 more |
| Accents and "&" evened out, where both find nothing | 1 more |

The label helps because a disc's name often holds more than the title (`Example Show: Season Three (Disc 2)`), while its
label is short (`EXAMPLE_SHOW_S3D2`). One of the three names with a phrase needs it too: the film's name is followed by
the name of its cut in brackets, which the cleaning of part A leaves.

Two choices for the owner:

- **B1. Build the label's search?** It is one more request to TMDb for a disc nothing else names, and it sends the
  volume label, which is sent today only for a disc without a name of its own. Recommended: yes.
- **B2. Even out accents and "&"?** Recommended: only for the order of the list, with no request of its own. A result
  that equals the name once both are evened out is listed first. It costs a few lines and finds almost nothing more.

If both are answered as recommended, part B gets its own plan and pull request, because it changes the lookup round, the
saved answers, a restart's reading of them, the six-month refetch and the sheet (`crates/clients`, `crates/engine`,
`crates/core/src/review_doc.rs`), which other sessions are close to today.
