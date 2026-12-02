# Remembered answers and a scan that lists other streams: design

Date: 2026-12-01. Status: approved by the owner on 2026-12-01. A small change, built as its own pull request after phase 3's
pull request 2 (review).

## 1. Why

lazymkv remembers a disc's review answers per title, each answer keyed by its stream's signature: kind, language, codec
family, channels, and position among identical streams (spec 5). A title is matched to a later scan by its playlist or
DVD title, segment map and duration, never by its streams.

If the disc is ripped again and its scan lacks one of two identical streams (two English PGS tracks, say), the
remaining stream takes position 0 and gets the first stream's answer, which may be the `drop` the owner gave the other
track. The remembered file then covers every stream, the track confidence is 1.00 and the job files with no hold
(phase 3's final review, finding E-I3, ruling T32-E24).

The owner ruled on 2026-12-01: **hold such a job.**

## 2. What the owner decided

1. **The rule.** Each remembered title keeps the list of its audio and subtitle stream signatures as they were when the
   answers were remembered. When a later scan's title has a different list, the remembered answers do not apply to
   that title.
2. **The job is always held** (answered 2026-12-01). Setting the answers aside does not hold a job by itself: the
   tracks would be decided as for a new disc, and a confident decision files (one remaining English track is 0.90,
   above the 0.85 threshold). So the title gets a review reason of its own, and the sheet says why in one sentence.
3. **Only that title's tracks** (answered 2026-12-01). The audio and subtitle answers of the title whose list differs
   are set aside. The other titles keep their answers. The disc's identity and each title's role (feature, cut,
   episodes) stay remembered: they are matched by playlist, segment map and duration, not by streams.
4. **The base.** Built on `phase-3-review` (the sheet lives only there); the pull request is opened from `main` after
   pull request 44 merges.

## 3. Approaches

- **A. Decide afresh, no reason.** The differing title's answers are dropped and nothing else changes. Not taken: the
  job is held only when the rules themselves are unsure, which is not what "hold such a job" asks.
- **B. Hold with a reason, the whole title's track answers set aside (chosen).** One list per title, one new review
  reason, the sentence on the title's audio and subtitles points.
- **C. Compare audio and subtitles apart.** A missing subtitle stream would leave the audio answers in force, with one
  reason per kind. Not taken: two reasons and two lists for a rare case; the owner chose the whole title's tracks.

## 4. The design

Everything below the first two points is the builder's call, listed in part 6 for the owner to check.

- **The list.** `RememberedTitle` gets `streams`: the signatures of the scan title's audio and subtitle streams, in
  scan order, as `remembered::signature` gives them. `decision::remember` writes it for every remembered title, an
  ignored one included. Video streams are not listed.
- **A file without a list.** The key is optional. A file written before this change has none and behaves as today:
  its answers apply by signature with no check.
- **The comparison.** A scan title's list differs from the remembered one when the two do not hold the same
  signatures, whatever their order. Since a signature carries its position among identical streams, this is the same
  as: some kind, language, codec and channel count has more or fewer streams than before. A stream missing, a stream
  added and a stream of another signature all differ; the same streams in another order do not, since no answer would
  land on another stream.
- **What is compared.** The streams of the scan title the remembered title matched (`remembered::matched_titles`), as
  the scan lists them, before any narrowing to the ripped file: Remember counts positions over the scan title.
- **When it differs.** That title's remembered audio and subtitle answers are not applied: its tracks are decided by
  the rules, with the owner's answers of this review if any. Its decision carries the new review reason
  `remembered_streams_differ`, so the job is held whatever the confidences are.
- **The reason.** `remembered_streams_differ` is the sixteenth review reason, after `subtitle_ambiguous` in spec 8.8's
  order. Like every other reason it is approved at the gate: approving the sheet, with or without a changed track,
  files the job.
- **The sheet.** The reason opens the title's audio point, and its subtitles point when that point has a track to
  answer, each with this sentence:

  ```
  1. Audio: this rip lists different tracks than your earlier answers for this disc were given for, so those answers were not used.
     The choices below were made without them.
  ```

  The owner approved this design with the second sentence as "The choices below are lazymkv's own." and changed it
  on 2026-12-02 to the one above, which is also true on a sheet that already carries the owner's answers.

- **Where the code goes.** `core::remembered` holds the list, the comparison and one function that gives a scan
  title's remembered track answers or says that the list differs; `decision::decide` takes that as an input and raises
  the reason; `lazymkv-dev decide`, which the engine's Decide runs, uses the function where it reads the remembered
  title today. `core` stays pure.
- **The file format.** It stays `lazymkv remembered v1`. The list is an added optional key; an older lazymkv reading a
  newer file ignores it and behaves as it does today.

## 5. Checks

- Tests: one of two identical streams missing holds the job with the new reason, and neither remembered answer is
  applied; a stream added holds it; a stream of another signature holds it; an unchanged list files as before at 1.00;
  the same streams in another order file as before; a file without a list behaves as before; on a two-title disc only
  the differing title loses its answers; `remember` writes the list; the sheet shows the sentence on both points.
- Phase 2's replays run again: the corpus recordings that use `--remembered`, `compare_job`, the `lazymkv-dev decide`
  tests. No recorded decision should change, since every recorded remembered file is without a list.
- Spec 5 and spec 8.8's table are amended; the rule and its rulings go into phase 3's notes.

## 6. Calls made for the owner to check

- **S1.** The comparison ignores order (part 4). If wrong: a rip whose scan lists the same streams in another order
  files without a hold; its answers still land on streams of the same signature.
- **S2.** An ignored title keeps a list too, but has no track answers, so it never raises the reason.
- **S3.** The file format string does not change. If wrong: nothing breaks; the string would only tell a reader that
  the key may be present, which the key's presence already tells.
- **S4.** Approving the hold without changing a track files the job and writes no new remembered file, as today's rule
  says (only an approval that carries an answer is remembered). A third rip with the same differing list is then held
  again. Changing any track on the sheet remembers the new list. If wrong: one more hold on a third rip. (Corrected
  after the final review: the earlier file stays, so every later rip with that list is held, until a track is changed
  on one of those sheets; `docs/phase3/remembered-streams.md`, S4.)
- **S5.** A job record that carries the new reason cannot be read by an older lazymkv, as with every reason or note
  added before. It matters only after a downgrade.
- **S6.** The subtitles point is opened by the reason only when it has a track to answer; the audio point always.
- **S7.** The reason is raised only for a title the plan files and that a remembered title matched; a remembered title
  that matches no scan title is unchanged (the plan already handles it).
