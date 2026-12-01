# Phase 3: remembered answers and a scan that lists other streams

These are the notes of the pull request that follows phase 3's pull request 2 (review, krcm0209/lazymkv#44). It builds
the owner's ruling of 2026-12-01 on that pull request's finding E-I3 (ruling T32-E24 in `docs/phase3/review.md`). The
design is `docs/superpowers/specs/2026-12-01-remembered-stream-list-design.md` and the plan is
`docs/superpowers/plans/2026-12-01-remembered-stream-list.md`. "Ruling" below means a decision with its reason and its
cost if it is wrong.

## The problem

lazymkv remembers a disc's review answers per title, each answer keyed by its stream's signature: kind, language, codec
family, channels and position among identical streams (spec 5). A title is matched to a later scan by its playlist or
DVD title, its segment map and its duration, never by its streams.

If the disc is ripped again and its scan lacks one of two identical streams (two English PGS tracks, say), the stream
that is left takes position 0 and with it the first stream's answer, which may be the `drop` the owner gave the other
track. Every stream then has an answer, the track confidence is 1.00, and the job files with no hold.

## The rule

The owner's words for it: **"Hold such a job."**

- Each remembered title keeps the list of its audio and subtitle stream signatures as the scan listed them when the
  answers were remembered (`RememberedTitle.streams`; `decision::remember` writes it for every title, an ignored one
  included).
- When a later scan's title lists other signatures (a stream missing, a stream added, or a stream of another
  signature), none of that title's remembered track answers is applied. Its tracks are decided by the rules as for a
  new disc, with the owner's answers of this review if there are any.
- That title gets the review reason `remembered_streams_differ`, the sixteenth, so the job is held whatever its
  confidences are.
- A remembered file written before this change has no list and behaves as before.

### What the owner answered on 2026-12-01

1. **Where to build it.** Pull request 44 was not merged. Answer: branch from `phase-3-review`, and open the pull
   request from `main` once 44 is merged.
2. **Always hold, or only when the rules are unsure.** Setting the answers aside does not hold a job by itself: one
   remaining English subtitle track is decided at 0.90, above the 0.85 threshold, and would file. Answer: always hold,
   with a reason of its own that the sheet states in one sentence.
3. **How much is set aside.** Answer: that title's tracks only. The other titles keep their answers, and the disc's
   identity and each title's role (feature, cut, episodes) stay remembered, since those are matched by playlist,
   segment map and duration.
4. **The design.** Approved as written, with its seven calls (S1 to S7 below).

### What the owner sees

The reason opens the title's audio point, and its subtitles point when that point has a track to answer:

```
1. Audio: this rip lists different tracks than your earlier answers for this disc were given for, so those answers were not used.
   The choices below are lazymkv's own.
```

Approving the sheet files the job, as for every other reason. Changing any track on the sheet remembers the new list
with the new answers when the job files.

## Where it is in the code

- `core::remembered`: `RememberedTitle.streams`, `stream_list`, `same_streams`, and `track_answers`, the one place a
  remembered title's track answers are taken from (`TrackAnswers::Given`, `Differ` or `Unmatched`).
- `core::decision`: `remember` writes the list; `DecisionInputs.remembered_differs` makes `decide` set the remembered
  track answers aside and raise the reason.
- `core::review`: `ReviewReason::RememberedStreamsDiffer`, after `subtitle_ambiguous`.
- `core::review_doc`: the sentence, and the reason opening both points.
- `lazymkv-dev decide` (`remembered_overrides`), which the engine's Decide runs: asks `track_answers` over the scan
  title, before the title is narrowed to the ripped streams.

The engine needed no change. It already writes the remembered file through `decision::remember`, reads it through the
store, and holds a job for any review reason; approval passes the reason like any other (`job::blocks_filing`).

## Rulings

The design's calls, which the owner approved with it:

- **S1.** The comparison ignores order: two lists are the same when they hold the same signatures. A signature carries
  its position among identical streams, so this asks whether each kind, language, codec and channel count has as many
  streams as before. If wrong: a rip whose scan lists the same streams in another order files without a hold; its
  answers still land on streams of the same signature.
- **S2.** An ignored title keeps a list too. It has no track answers and is not planned, so it never raises the reason.
- **S3.** The file format string stays `lazymkv remembered v1`. The list is an added optional key (`streams`), written
  after `role`; an older lazymkv reading a newer file ignores it and behaves as it did. If wrong: nothing breaks.
- **S4.** Approving the hold without changing a track files the job and writes no new remembered file, as the rule of
  pull request 2 says (only an approval that carries an answer is remembered, T32-E14). The earlier file stays, so
  every later rip whose scan has the differing list is held again, until the owner changes a track on one of those
  sheets; that approval writes a new file with the new list, and the next rip files without a hold. The design said
  "a third rip ... is then held again" and gave the cost as "one more hold on a third rip"; the final review found
  that this understates it, and the sentence above is the exact one. The other way, which the owner was offered with
  the design and did not take, is to write the file on a plain approval too. If wrong: a hold on every later rip of
  such a disc until one answer is changed.
- **S5.** A job record that carries the new reason cannot be read by an older lazymkv, as with every reason or note
  added before. It matters only after a downgrade.
- **S6.** The reason opens the subtitles point only when that point has a track to answer; the audio point always.
- **S7.** The reason is raised only for a title that is planned and that a remembered title matched. A remembered
  title that matches no scan title is unchanged: the plan already handles it.

Rulings made while building:

- **B1.** The work was built in this session, task by task and test first, with one independent review of the whole
  branch at the end, without asking the owner to choose between that and a reviewer per task. Why: the brief said to
  write a short plan and build it, and the owner prefers few prompts. If wrong: no per-task reviewer.
- **B2.** The test helper `remembered_for` of `crates/dev/src/cmd/decide.rs` kept its signature; the new tests set
  `streams` on the value it returns. The plan had given it a new argument. Why: seven existing calls would have
  changed for nothing. If wrong: nothing.
- **B3.** The existing test `decide_applies_a_remembered_decisions_track_overrides` is the test that a file without a
  list decides as before; no copy of it was added under the plan's name. If wrong: nothing; the behaviour is pinned.
- **B4.** `docs/phase2/engine.md` was left as it is: it names the remembered file's format string, which did not
  change, and does not list its keys.
- **B5.** The phase 3 design's table of points (part 6.2) and its Remember paragraph (part 6.6) were amended with the
  new reason, beside spec 5, spec 8.8's table and spec 11's Remember line.
- **B6.** A remembered title that holds no track answer never raises the reason, whatever its list (`track_answers`).
  This narrows S2 and S7: a title remembered as ignored can be planned on a later rip, when the plan does not take
  the remembered roles because another remembered title matched nothing, and it would then have been held with a
  sentence about answers that were never given. If wrong: nothing is misapplied, since there is no answer to apply.
