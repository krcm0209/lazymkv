# Two sentences after phase 3's acceptance

These are the notes of a small pull request that builds two of the owner's rulings of 2026-12-14 on phase 3's
acceptance (pull request krcm0209/lazymkv#60, its notes `docs/phase3/acceptance.md`): OR-5 on finding AC-4 and OR-11 on
finding AC-9. It is later work, not tied to a phase, and it changes no acceptance note. "Ruling" below means a decision
with its reason and its cost if it is wrong; the rulings made in this pull request are named MT-E1 and up. The names,
paths and reasons in the examples are made up: `S:\staging` stands for the staging root.

## OR-5: a job that waits for the share says the share does not answer

**The finding (AC-4).** On `ctrm-01` the cable was pulled during the rip. MakeMKV failed the title itself
(`MSG:5003`, exit code 0), the engine classed the failure by the staging share's health as Output with
ShareUnreachable, and the job waited in AwaitingShare with the message `MakeMKV reported the title failed (exit code
0)`. That said neither that the share was gone nor that the job waited. The owner ruled "Fix the sentence": a job that
waits for the share will say that the share does not answer, and the title's `attempts` count stays as it is.

**The change.** The staging share's health now carries sentence 13 of pull request 5 (`docs/phase3/failures.md`),
`<root> does not answer (<why>)`, when the share does not answer. While it does not, every failure that health classes
gets `; ` and sentence 13 after its own sentence, as T35-R14 already does for the other steps. AC-4's job now waits
with:

```
MakeMKV reported the title failed (exit code 0); S:\staging does not answer (no route to the server)
```

and its notification reads (the text of that time; today's messages are in `crates/engine/src/words.rs`):

```
event: waiting
message: waiting: share: MakeMKV reported the title failed (exit code 0); S:\staging does not answer (no route to
the server)
```

A share that answers leaves every sentence as it was, and so does a full share (AwaitingSpace). The `attempts` count
is not touched: it still counts the rips that ended `Ripped`.

**In the code.** `StagingHealth` (`crates/tools/src/makemkv.rs`) holds `unanswered`, sentence 13 or None, in place of
the `share_healthy` flag, which is now a method. `StagingHealth::classed` gives the class and the message together.
The engine's `staging_health_of` (`crates/engine/src/steps.rs`) writes sentence 13 from the same `reach` answer that
gives the class, so the share is asked no second time (T35-E28's rule). `rip_outcome` and `copy_outcome` use
`classed`, and so do the engine's `staging_write_failure` and `unlisted_title_failure`, which now take the message.

## OR-11: a title that was never extracted gets its own line

**The finding (AC-9).** On `pixelogic-03`, a whole-disc copy, the owner's answer named one title and left the other
out. Decide wrote `t01-00278: not wanted; nothing is filed for it and its rip is kept` (sentence 22 of pull request 4,
`NOT_WANTED_LINE`), though that title was never extracted and no rip of it exists. It was pull request 6's open point 3
(`docs/phase3/whole-disc-copy.md`). The owner ruled "New words": such a title gets its own log line.

**The change.** For a title the plan does not want whose record shows `attempts` 0, Decide writes in `job.log`:

```
t01-00801: not wanted; nothing is filed for it and it was never extracted from the copy
```

A title with a rip keeps sentence 22 as it was. In the code: `NEVER_EXTRACTED_LINE` and `leave_out_not_wanted` in
`crates/engine/src/steps.rs`.

## Rulings

- **MT-E1 (what OR-5 covers).** Sentence 13 is added wherever the staging share's health classes a failure, not only
  to the rip MakeMKV failed: a rip or an extraction that ended without its one file (MakeMKV's failure, no success
  summary, a title folder that could not be listed or does not hold exactly one `.mkv`), one killed for silence or by
  the exit wait, the same for a copy, a staging folder that cannot be emptied before a rip, an extraction or a copy, a
  unit's write error on staging in step 10 (T5-R56), a title folder VerifyFile cannot list, and a complete copy that
  cannot be seen. Why: OR-5's words are about any job that waits for the share, each of these waits with the same
  gap, and one function does it for all. If wrong: those messages lose their tail again; no class and no state depends
  on it. Accepted by the owner on 2026-12-14.
- **MT-E2 (the words of OR-5).** Sentence 13 as it stands, after `; `, with no words that the job waits. Why: it is the
  sentence the other steps already add in the same case (T35-R14), and the job's state and the `waiting` notification
  say that it waits. If wrong: the tail's words change in `staging_health_of` only. Accepted by the owner on
  2026-12-14.
- **MT-E3 (when a title was never extracted).** `attempts` 0 is read as "never extracted": `attempts` counts the rips
  and extractions that ended with their file. Only a title of a whole-disc copy reaches Decide with none, since a direct
  rip, and a copy that fell back to one, rips every planned title first. If wrong: a title whose extraction was started
  and failed before a later answer left it out would get the new line while a partial extraction of it may lie in
  staging until its retention ends. Accepted by the owner on 2026-12-14.
- **MT-E4 (OR-11's words).** `not wanted; nothing is filed for it and it was never extracted from the copy`. Ruled on
  by the owner on 2026-12-14: "Keep as built" (see below). Why: it keeps sentence 22's head, so a reader of `job.log`
  sees one family of lines, and "from the copy" says where the title still is. If wrong: one constant changes.
- **MT-E5 (a complete copy that cannot be seen).** Its failure was classed by a health the code assumed lost when none
  had been read; it now reads the health then. That case cannot arise: a copy is left as it is only when it is complete,
  and the share is asked before then. Why: an assumed loss has no sentence 13 to give. If wrong: nothing, the branch is
  not reached. Accepted by the owner on 2026-12-14.

## The owner's answers

On 2026-12-14 the owner was asked which words a title that was never extracted should get, since the earlier notes did
not settle them. The recommendation was the words as built; the others offered were `not wanted; nothing is filed for
it and it was not extracted` (the word of sentence 18 of pull request 6) and `not wanted; nothing is filed for it and it
has no rip`. The owner answered **"Keep as built"**, so the line stays
`not wanted; nothing is filed for it and it was never extracted from the copy`.

The owner merged the pull request (krcm0209/lazymkv#63) on 2026-12-14 as main `5f288d3`. Asked then for the rulings
left open, the owner answered **"Accept MT-E1 to MT-E5 as recommended"**. So every ruling of these notes is accepted,
and nothing of OR-5 or OR-11 is open.

## Tests

Each change had its failing test first:

- OR-5: `a_title_makemkv_failed_with_staging_lost_waits_saying_the_share_does_not_answer` (`engine_failures`) runs
  AC-4 on the stand-ins: the write-error rip with the staging root lost at the rip's start waits in AwaitingShare with
  MakeMKV's sentence and sentence 13. Beside the code:
  `a_title_makemkv_failed_on_a_lost_share_says_the_share_does_not_answer` and
  `a_copy_failed_on_a_lost_share_says_the_share_does_not_answer` (`tools`), and the lost-share cases of
  `a_rip_that_did_not_exit_is_classed_with_read_errors`,
  `a_title_folder_that_cannot_be_listed_reads_the_staging_health_once`,
  `a_unit_staging_error_is_classed_by_the_share_check_and_a_failed_one_is_unknown` and four `makemkv_driver` tests,
  which now assert the message.
- OR-11: `a_title_never_extracted_gets_its_own_not_wanted_line` (`engine_copy`). The direct rip's line keeps its test
  in `engine_unsure`.
