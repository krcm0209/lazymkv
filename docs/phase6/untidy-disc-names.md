# Phase 6, PU-14: a film or show is found when the disc's name is untidy

These are the notes of PU-14 (design, section 16.1), built early, before the rest of phase 6. The first part cleans the
disc's name. It was built on the branch `claude/lookups-untidy-names-5adeab`, cut from main `4b199eef`, by the plan
`docs/superpowers/plans/2026-12-27-untidy-disc-names.md`. The owner ruled on it on 2026-12-25, as finding F15 of phase
4's acceptance (`docs/phase4/acceptance.md`). The second part lists what the volume label finds on the review sheet. It
was built on the branch `claude/label-search-suggestions`, on top of the first.

## What changed

Some discs carry a name such as `EXAMPLE FILM - Ultra HD Blu-ray™`. lazymkv asked TMDb for the whole of it, and TMDb
found nothing. Now the format phrase at the end is dropped before the search, with its trademark sign and the hyphen
before it, so TMDb is asked for `EXAMPLE FILM`.

The change is in `crates/core/src/lookup/name.rs`. The search and the comparison of its results both read the cleaned
name, so they follow by themselves. A disc found this way is judged like any other: one plausible result and a fitting
running time give 0.90 (section 8.1, step 4), which files by itself. One small change in `crates/clients/src/chain.rs`
goes with it (R7).

## The rules (rulings PU14-R1 to R8)

- **R1. What a phrase is.** The last words of the name, all from this list: `Ultra HD` (also `Ultra-HD`, `UltraHD`),
  `4K`, `UHD`, `Blu-ray`, `Bluray`, `BD`, `DVD`; `Disc` straight after a Blu-ray word; `3D` or `S3D` after another word
  of the list. Each may carry ™ or ® and may stand in brackets, in any case. A disc number or a season marker after the
  phrase does not hide it.
- **R2. When it counts.** Only when it holds a trademark sign. `Example - Ultra HD` and `EXAMPLE_UHD` keep today's rule.
  Why: a title may end in the words themselves, such as a scenic disc named `Fireplace 4K Ultra HD`, and it is found
  today. All three recorded phrases carry the sign. If wrong: a disc with the phrase and no sign is still not found.
- **R3. It goes from both forms** that are searched, the cleaned name and the name with its tags kept (ruling H1).
  Otherwise `The Story of Us - Ultra HD™` would find nothing, because the cleaned form also loses `Us`.
- **R4. The separators before it go too:** a hyphen, a dash, a colon or a bar standing alone. One with no phrase after
  it stays, as today. A phrase starts after the last separator, so in `Example 4K - Ultra HD™` the `4K` stays.
- **R5. `3D` never starts a phrase,** so `PIRANHA 3D Blu-ray™` is still searched as Piranha 3D.
- **R6. A placeholder with a phrase is still a placeholder.** `UNTITLED - Blu-ray™` is never searched. The first version
  of the change missed this: it would have searched for a film named Untitled. The measurement below found it.
- **R7. A job that was already searched keeps its answers** when the new version is installed. A new rip of the disc is
  searched with the new name. A search that still waits for TMDb is asked with the new name too. If that name has no
  letter (`1917 - Ultra HD Blu-ray™` is now read as `1917`, which section 8.1 never searches), the waiting search is
  dropped. Without that the job would have waited for ever.
- **R8. A bare year before a phrase stays in the form with the tags.** `Blade Runner 2049 - Ultra HD™` is searched as
  `Blade Runner` and as `Blade Runner 2049`, and a result that equals the longer name wins (ruling H1). A release year
  costs one more request and nothing else. A year in brackets leaves both forms.

The season and the disc number are still read from the whole name.

## The measurement

Made on 2026-12-27 with a scratch program that is not in the repository. It printed what the code makes of each name,
before and after the change. No request was sent to TMDb.

| Names | How many | What changed |
|---|---|---|
| Public: every disc name and volume label of the 2,782 scans in TheDiscDB's data | 4,067 | none |
| Recorded: the names and labels of `corpus/` and of the owner's private recordings | 37 | 3, each the phrase alone |
| Made up: each public name with four phrases that carry no sign | 16,268 | none |
| Made up: each public name with ten phrases that carry a sign | 40,670 | see below |

- **No recorded name that finds its title today loses it.** Only names that carry a phrase can change at all, and no
  public name carries one. So the public scans whose name equals the show's title are the same before and after: 1,601
  by the disc's name and 1,521 by the volume label.
- **The three recorded names.** Two become the film's name exactly. The third becomes the film's name followed by the
  name of its cut in brackets (`EXAMPLE FILM (Unrated)`), and TMDb's title does not hold that. Only the volume label
  would find it.
- **The made-up names with a sign.** 40,426 give exactly what the name without the phrase gives. In the other 244 the
  cleaned form is the same and only the form with the tags differs: 120 end in a year, which now stays (R8), and 124
  end in a plain tag with no separator before the phrase (`EXAMPLE_UHD_ULTRA_HD™`), which counts as part of it. The
  season and the disc number are the same in all of them.

What this does not show. The public data holds shows only. Its names come from MakeMKV, which drops the phrase itself,
so it cannot say how many discs carry one. And the three cleaned names were not sent to TMDb: that is a live request,
which needs the owner's word. During phase 4's acceptance TMDb found nothing for two of the three names, sent with the
phrase.

## The second part: the label suggests films and shows

The owner answered both questions on 2026-12-27 ("Accept all"). **B1:** the volume label is searched too, as a
suggestion on the review sheet. **B2:** accents and "&" are evened out only to order that list. Why, on the same 2,782
public scans:

| What is compared with the show's title | Scans it finds |
|---|---|
| The disc's name, as today | 1,601 |
| The volume label, where the name finds nothing | 272 more |
| Accents and "&" evened out, where both find nothing | 1 more |
| None of these | 908 |

A disc's name often holds more than the title (`Example Show: Season Three (Disc 2)`), while its label is short
(`EXAMPLE_SHOW_S3D2`). A row on the sheet looks like this:

```text
   2. TV show   Example Show (2005)   TMDb 900403   <- found by the disc's label
```

The plan is `docs/superpowers/plans/2026-12-27-label-search-suggestions.md`. Its rulings:

- **PU14-S1. The search is made while the sheet is built, and is not saved.** So no plan, decision or replay can read
  it, and a film it finds is filed only when the owner picks it. The first idea was one more step in the lookups with a
  saved file of its own. That would have changed the status file, the restart and the six-month refetch too. Cost: TMDb
  is asked again each time such a sheet is built, and the sheet waits for the answer, at most 10 seconds.
- **PU14-S2. When it is made.** The plan has no TMDb ID and no plausible result, the sheet is not built for a film or
  show the owner picked, and the label says something else than the name. A disc whose name was its label is not
  searched twice, and a placeholder label is never searched.
- **PU14-S3. One request,** for the label's cleaned form.
- **PU14-S4. Its rows come after today's rows,** so the number of an older row means what it meant. A film or show
  already listed is not repeated, and at most five are added. Enter never takes one. First come the results that equal
  the label with its tags kept (`PIRANHA_3D` is searched as `PIRANHA`, and `Piranha 3D` comes first), then those that
  equal what was searched, then the rest.
- **PU14-S5. When TMDb does not answer** the sheet is shown without those rows, and one sentence says so.
- **PU14-S6. The number of such a row is not sent unseen.** The search is made again for each sheet, so row 7 can be
  another film the next time. `lazymkvctl review JOB --answer "identity=7" --yes` is therefore refused for such a row.
  The refusal names the film it is now and the words that take it, for example `identity=movie 900403`. The guided
  questions, and the printed line without `--yes`, send the film's own ID, so they need no such rule.

What is sent: the cleaned label goes to TMDb. Before this, a label was sent only for a disc with no name of its own.

## The reviews

**The first part.** One fresh reviewer read the whole change and ran about 150 difficult names through the old and the
new code. Two faults in the first version were found and fixed, tests first. A title that ends in a year was cut to
another film's name (`Blade Runner 2049` to `Blade Runner`; now R8). And `Ultra HD` counted without a sign, so a title
that ends in those words lost them (now R2). The waiting search of R7 was the third.

**The second part.** One fresh reviewer read the change and followed every reader of the list. Nothing the label finds
can file by itself. One real fault was found and fixed, tests first: a number typed with `--yes` could name another
film than the one the owner had read (now S6). Two small ones were in the order of the list: the label's tags were not
looked at, and a title with a `™` could be missed (now S4).

## Tests

**The first part.** Nine new tests: six in `name.rs`, two in `lookup/tests.rs` and one in `chain.rs`. No old test
changed.

- After the review's fixes, on the Mac: all unit tests of `lazymkv-core` (2,494) and `lazymkv-clients` (109) pass.
- Before those fixes, on the Mac, the whole workspace without `lazymkv-ocr` and the real-`mkvmerge` tests: 5,759 passed,
  0 failed, 6 ignored. It was not run again there after the fixes. The pull request's CI does that on three systems.

**The second part.** Eleven new tests: two in `name.rs`, three in `review_doc.rs`, one in `review_tv.rs`, one in the
terminal client and four in `engine_unsure.rs`, which run the whole engine. No old test's expectation changed. On the
Mac, after the review's fixes: all unit tests of `lazymkv-core` (2,500) and `lazymkv-ctl` (200), the 71 unit tests of
`lazymkv-engine` that touch the review, and 161 whole-engine tests in five files pass, 0 failed. The whole workspace was
not run there. The pull request's CI does that on three systems.

## Limits

- A phrase in the middle of a name stays. Words that are not on the list stay too: `EXAMPLE FILM - Limited Edition
  Blu-ray™` is searched as `EXAMPLE FILM - Limited Edition`, which finds nothing, as today.
- These stay as they are today: a phrase with no sign, or with `(TM)` or `(R)` in place of one; one followed by a year,
  a region or a disc number in brackets; and one written without a space (`FILM-Ultra HD Blu-ray™`).
- A title that itself ends in such words and a trademark sign would lose them. No public or recorded name does.
- The label is not searched for a disc whose TheDiscDB entry has a title but no TMDb ID when the label says the same as
  the disc's name. It is not searched either when Windows could not read the label and the disc has no name, although
  MakeMKV's scan may hold one. Both are rare.
- **Found, not changed:** a plain label that ends in a title's year (`BLADE_RUNNER_2049`) is searched without it, as
  before (section 8.1). R8 covers only names with a phrase.
