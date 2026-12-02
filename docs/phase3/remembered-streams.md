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
   The choices below were made without them.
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
  such a disc until one answer is changed. The owner was asked again on 2026-12-01 with this exact cost and answered:
  "Yes, keep as built".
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

## The replays, run again

The owner's condition for this pull request was that phase 2's replays be run again. They were run on 2026-12-01 on
the Mac, with the evidence clone given as `LAZYMKV_EVIDENCE`, while the work still sat on pull request 44's branch at
its last commit, `34e5108`. **No recorded decision changes.** Pull request 44 was then merged as main `11aff38`, whose
files are the same as that commit's, and this work's commits were moved onto main with no file changed, so the
results below are those of this pull request's code.

1. **The whole workspace**: 3,724 passed, 0 failed, 5 ignored, with

   ```
   cargo test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- --skip real_mkvmerge --test-threads=2
   ```

   This holds `compare_job` (5 tests: the engine's
   plan and decisions against `lazymkvctl plan` and `decide` on a job's own recording), `lazymkv-dev decide` over its
   stored documents, `crates/dev/tests/decide.rs` (each of the four recordings' rip labels against its goldens and its
   expected plan and decision), `crates/dev/tests/plan.rs` (15 recorded plans) and the golden check (49 pass, 0 fail,
   16 skipped).
2. **What that run skips on the Mac:** the subtitle text comparisons, since the OCR text is kept on the NAS and not in
   the evidence clone (44 `skipped:` lines, each naming its input). Those sections read no remembered answer.
3. **The old program against the new one.** `lazymkv-dev` was built from `34e5108` (the code main now holds as
   `11aff38`) and from this branch. Each ran `plan` on the four recordings and `decide` on every folder of each: 25 pairs of runs, and in all
   25 the standard output, the error output and the exit code are the same, byte for byte. Nine of them are whole
   `decide` documents with their plan and decision sections, four are plans, and twelve are folders that are not rip
   labels, refused the same way by both.
4. **Recordings with a remembered file:** there are none. No file named `remembered` is in the corpus or in the
   evidence clone, so no recorded decision was ever made with one. Decisions with a remembered file exist only in
   tests on stand-ins, and those pass unchanged: `decide_applies_a_remembered_decisions_track_overrides`,
   `a_remembered_override_follows_its_stream_under_the_eng_selection`,
   `a_remembered_decisions_track_overrides_reach_decide_json`,
   `a_first_pass_decide_applies_the_jobs_remembered_copy_not_the_data_folders_file`,
   `a_decide_after_restart_applies_the_jobs_remembered_track_overrides` and
   `the_same_disc_ripped_again_files_without_a_hold`.

What does change, by design: a remembered file written from now on holds `streams` for each title, and a decision
made with a remembered file whose list differs from the scan's is held instead of filed.

Not run here: the mini PC and the three CI systems. CI runs when the pull request is opened.

One engine timing test, `owner::tests::a_panicking_step_fails_its_job_and_gives_the_token_back`, failed once in an
earlier run of the suite, made while another process kept the machine busy. It passed in the run above and three
times out of three alone, and this work does not touch what it tests. For the owner's list, as a test that depends on
timing.

## Tests

- `core::remembered`: `stream_list_names_the_audio_and_subtitle_streams_in_order`,
  `a_title_remembered_without_a_list_is_the_same_streams_whatever_the_scan`,
  `a_missing_an_added_and_a_changed_stream_differ`, `the_same_streams_in_another_order_are_the_same`,
  `track_answers_gives_the_matched_title_or_says_the_list_differs`,
  `a_title_remembered_without_a_track_answer_never_differs`,
  `a_remembered_title_without_a_list_writes_no_streams_key_and_reads_back`.
- `core::decision`: `a_remembered_list_that_differs_holds_the_title_and_applies_no_remembered_answer` (one of two
  identical streams missing), `a_remembered_list_that_matches_files_as_before`,
  `the_owners_answers_still_apply_when_the_remembered_list_differs`,
  `remember_stores_the_list_for_an_ignored_title_too`, and the expected values of Remember's earlier tests.
- `core::review` and `core::review_doc`: the reason's spelling and place;
  `the_remembered_reason_opens_the_audio_and_the_subtitles_point`,
  `the_remembered_reason_opens_no_subtitles_point_without_a_subtitle_item`,
  `the_remembered_reason_follows_another_reason_of_its_point`.
- `lazymkv-dev decide`: `a_remembered_decision_with_the_scans_own_list_decides_the_same` (both selections),
  `a_remembered_decision_for_another_list_is_held_and_not_applied`.
- The engine (`crates/fake-tools/tests/engine_file_phase.rs`): `a_remembered_file_for_another_stream_list_holds_the_job`
  (held, approved unchanged, filed, the earlier file untouched),
  `a_differing_job_approved_with_an_answer_is_remembered_for_its_own_list` (held, answered, filed, remembered anew,
  ripped again and filed without a hold), and `a_reviewed_job_is_remembered_when_it_files` now checks the list.

## The final review

One independent review of the whole branch found nothing critical. It asked for the replays to be recorded (above),
for S4's cost to be stated exactly (done, in S4), and named three gaps in the tests, which were closed. It also
raised two small points:

- The sheet's second sentence was first "The choices below are lazymkv's own.", as the owner approved it with the
  design. On a sheet of a job that already carries the owner's own answers (a filed job, or one held again after an
  answer) that is not exact. The owner was asked on 2026-12-02 whether to change it to "The choices below were made
  without them.", which stays true there, and answered: "Yes, change it". The sentence, its three tests, the design
  and the plan were changed that day; nothing else in the code changed, so the replays' results above stand.
- The reason opens the audio point even for a title that has no audio track to answer (call S6). Such a title would
  normally be held with `no_wanted_audio` as well. Left as it is, for the owner's list.
