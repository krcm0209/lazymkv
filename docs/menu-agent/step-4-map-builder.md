# Agent mode, step 4: the map builder

These are the notes of step 4 of agent mode, first pull request, branch `claude/agent-mode-map-builder`. The plan is
`docs/superpowers/plans/2026-12-10-menu-agent-mode-map-builder.md` ("the plan"). The design is
`docs/superpowers/specs/2026-12-04-menu-agent-mode-design.md` ("the design"). These notes are written for the owner and
for whoever builds the second pull request of step 4. "Ruling" below means a decision with its reason and its cost if
it is wrong. The plan's own rulings are named MB-1 to MB-17. Rulings made while the build ran are named in their own
place below.

The notes say what the pull request delivers, how it looks, the owner's answers, every ruling, the rules as built, the
known limits, and at the end what the build found and how it was checked.

## What this pull request delivers

A way to make a disc's menu map from answers and sessions that are already stored, with no agent and no disc. Given
the answer of an explorer, the answer of a checker, the answer of a reader, the lines text recognition read from the
label pictures, and the folders of the sessions they name, the builder makes a map folder. The same rules the trial
ran as scripts now run as Rust code that can be tested.

It does not start an agent, run a session, run a disc's Java, or read a disc. It does not talk to the engine: the
engine does not call it yet. That is the second pull request of step 4 (the session tool, the agent's command, the
replayer and the three briefs). Nothing here changes what a job does.

The pull request holds:

- **The answers' reader** in `lazymkv-core`: the three answer forms (`parse_explorer`, `parse_checker`, `parse_reader`),
  described in `docs/menu-agent/answer-format.md`.
- **The rules on values** in `lazymkv-core::menu`: which claims the explorer merge drops, what each kept claim does to
  the map, what the blind check settles, how two readings agree, how a note is spelled.
- **The files' part** in `lazymkv-tools::menu_build`: making the map folder, reading a session folder safely, the
  label pictures, the explorer merge, the blind check, the replays, and a map saved whole or not at all.
- **The whole build**, `build_all`, which runs the stages in the trial runner's order over an inputs file's names.
- **A developer verb**, `lazymkv-dev menu build INPUTS --out DIR`.

No new crate. The one change to `Cargo.lock` is the line the plan names (the `png` crate, already in the workspace,
now also used by `lazymkv-tools`).

## How it looks

### The verb

```text
lazymkv-dev menu build INPUTS --out DIR
```

`INPUTS` is a JSON file (at most 1 MiB). `DIR` is the map folder to make; it must not exist, and its parent folders
are made when they are missing. The verb reads the inputs, runs every stage the inputs have what it needs for, and
prints one line for each stage and one last line.

### The inputs file

The developer writes it. It is the only place that knows where answers and sessions are. Every key is checked and an
unknown key refuses the file. Names of sessions are relative to `sessions`; the other paths are absolute. This example
is made up:

```json
{
 "form": "lazymkv menu build inputs v1",
 "slug": "made-up-1",
 "disc_id_sha1": null,
 "listing_sig": null,
 "made": {"by": "agent-explorer", "checked_by": "agent-checker", "date": "2026-12-10"},
 "sessions": "/work/sessions",
 "explorer": {"folder": "explorer-1", "answer": "/work/explorer-1/answer.json"},
 "checker": {"answer": "/work/checker-1/answer.json",
             "sessions": {"play": "play/v-play-1", "c001": "checker-1/v-c001-1"}},
 "reader": {"answer": "/work/reader-1/answer.json"},
 "guard": {"c001": {"luma": ["a made-up line"], "inverted": null}},
 "replays": {"play": [{"session": "replay-play-1", "exit": 0}, {"session": "replay-play-2", "exit": 0},
                      {"session": "replay-play-3", "exit": 0}]}
}
```

- `checker`, `reader`, `guard` and `replays` may be `null` or left out. The build then ends after the last stage it has
  inputs for. `checker.answer` may be `null` too; then only Play can be checked.
- `made` is stored in the map as it is. It must be an object; its keys are the caller's (ruling MB-7).
- An id is `play` or `c` and three digits; the ids of `guard` are never `play`. `inverted` may be `null` or left out.
- A session name has no `..` and does not start at the root.
- `slug`, `disc_id_sha1`, `listing_sig` and `made` are checked as the new map's own validation checks them, so a slug
  the map format refuses is an inputs file that does not follow its form (exit 2), not a failed build.

### What it prints

```text
explore choices=2 dropped=0
select ids=2 streams=1
confirm checked=2 kept=0 relabelled=0 split=0
replay replayed=2 failed=0
BUILD ok level=replayed choices=2
```

- `explore`: the choices in the map, and the claims the rules dropped.
- `select`: how many ids the blind check is about, and how many audio streams hold a role word.
- `confirm`: how many ids are now `checked`, how many were kept as they were, how many labels became the checker's
  reading, how many settled by the split. An id that was not checked at all (no session, or no row in the checker's
  answer) counts as kept, once.
- `replay`: how many ids are now `replayed`, how many had a failed replay.
- The last line: `L` is the map's lowest level (`read`, `checked` or `replayed`), as the map reader gives it. A map
  with a choice that nothing selected stays at `read`.
- A build that ends because there is nothing to confirm is still `BUILD ok`, and the last line says why:
  `reason=no role choice` (no id but Play) or `reason=play has no effect`.
- Only `explore`, `select`, `confirm` and `replay` print a line, each once it has finished; `replay` prints its line
  even when no id had runs (`replay replayed=0 failed=0`). The check, the third readings and the guard never print
  one: what they found shows in the `confirm` line.
- A build that fails prints the lines of the stages that finished, then `BUILD failed at STAGE: REASON`.

### Exit codes

| Code | Meaning |
|---|---|
| 0 | `BUILD ok`. |
| 1 | `BUILD failed at STAGE: REASON`. STAGE is `explore`, `select`, `check`, `guard`, `confirm` or `replay`. |
| 2 | A usage error, an inputs file that cannot be read or does not follow its form, or a `DIR` that exists. |

### What stays after a failure

- A bad or unreadable explorer answer, a `sessions` folder that is missing and an explorer's folder that is missing
  fail at `explore` before anything is made. A failure inside the explore takes the folder away again, and the parent
  folders the build made.
- A failure at a later stage leaves the folder as the last finished stage left it. That is always a whole, valid map
  at a lower level, because every stage saves all or nothing (MB-14).
- A folder that existed before is never touched: the verb refuses it before it reads the inputs.
- `build_all` hands back a failure's stage, its reason and the lines of the stages that finished (`BuildFailure`), so
  the verb prints them before the failure's line.

### What is never printed

Nothing printed holds a label, a reading, a heading, a recognised line, or a path from the inputs. A refusal of an
answer says only which role's answer it was (`the checker's answer is not of its form`). The parser's own sentence
can hold key names from the file, so it is not shown. A refusal of the inputs names the part of the form (`explorer`,
`checker.sessions`) and quotes nothing from the file.

## The owner's answers

On 2026-12-10 the owner said "Approve it" to the plan, which means its three recommended answers:

1. **Step 4 in two pull requests?** Yes. This one builds the map builder, proven on the Mac from the trial's stored
   answers and sessions. The second builds the session tool, the replayer and the briefs and is proven on the mini PC.
2. **Which maps prove the builder?** The 18 maps of the trial's second run (13 mapped discs and 5 unmapped, frozen at
   `09ae190`), not the 13 key maps. The builder must make each map file and each script byte for byte and each label
   picture pixel for pixel.
3. **May `lazymkv-tools` use the `png` crate?** Yes.

Not covered by that yes: a push, a pull request, and anything on the mini PC.

## Rulings

None of the planner's rulings (MB-1 to MB-17) has been ruled on by the owner in words. The owner's yes to the plan
covers the three questions only.

### The planner's rulings (MB-1 to MB-17)

- **MB-1 (two pull requests).** Question 1's answer. If wrong: one more plan to approve and one more stop. One pull
  request would hold about twice the code in one review, and all of step 4 would wait for the mini PC.
- **MB-2 (the proof's maps).** Question 2's answer. If wrong: the builder is proven equal to the trial's Python, not to
  the answer key, so what the trial missed (2 of 11 discs) the builder misses too. The 13 key maps stay the replayer's
  proof in pull request 2 (317 entries).
- **MB-3 (`png`).** Question 3's answer. If wrong: one `Cargo.lock` line (a new edge, no new package, no new version).
  The other way was about 250 more lines of lazymkv's own PNG code to review and keep safe against bad files.
- **MB-4 (the rules are the trial's as run).** Where the design's words and the trial's frozen rules differ, the
  builder does what was run and passed: a claim without an effect is a choice at `read` with a note; a reading of the
  one word `on` under a heading that reads as the map's label settles as that label (round 2); an empty Play label is
  stored as `[no text]`. If wrong: part 8.3 of the design is looser than the code, and these notes say so.
- **MB-5 (where the code lives).** Rules in `lazymkv-core::menu`, files in `lazymkv-tools::menu_build`, the verb in
  `lazymkv-dev`. If wrong: none known; the engine already depends on all three.
- **MB-6 (the map in memory is a JSON value).** The builder holds a map as `serde_json::Value`, as the Python holds a
  dict, and checks it with the existing `validate` before every save. If wrong: less help from the type system than
  `MenuMap` would give. In return a number keeps its spelling (`12` stays `12`), an unknown key survives, and byte
  equality does not depend on a second set of types.
- **MB-7 (`made` is the caller's).** The builder writes the `made` block it is given and adds nothing. If wrong: the
  design's part 10 (the map records that an agent made it and with which briefs) is met only as far as the caller
  fills it; step 5 decides the fields. The trial's maps say `agent-explorer` and hold no brief's identity.
- **MB-8 (the guard takes lines).** For each choice the guard applies to, the builder is given the lines lazymkv's
  text recognition read from the frame, plain and inverted, and looks for the role words itself. If wrong: running the
  recognition on a frame (a new mode of the `lazymkv-ocr` worker) is still to be built, in pull request 2 or step 5.
- **MB-9 (no lock file).** The Python locks a map folder against a second tool. The builder does not: one process owns
  a job's map. If wrong: two processes given one folder could overwrite each other's save.
- **MB-10 (untrusted reads).** Every file taken from a session or a role folder is read only when it is a plain file
  with one link, not reached through a link or a reparse point, and within its limit; anything else counts as
  unreadable. If wrong: none known.
- **MB-11 (how two readings agree).** Text is normalised (NFKD, characters of a combining class other than 0 dropped,
  lower-cased as Rust does it plus `ß` to `ss` and final sigma to sigma, every run of white space one space, trimmed);
  both must be non-empty and equal. Python folds case by a longer table. If wrong: two readings that differ only by
  one of the rarer folds count as different, which is a miss and never a wrong role.
- **MB-12 (replays come in as folders).** `apply_replays` is given each entry's stored replay sessions and their exit
  codes; running them is pull request 2's. If wrong: none known.
- **MB-13 (a developer verb).** `lazymkv-dev menu build INPUTS --out DIR` runs every stage the inputs allow. The
  inputs file names folders and files; it is the only place that knows a layout. If wrong: one more verb and one more
  small form to keep.
- **MB-14 (a whole map or none).** The map folder is made new by `create_map`; every later stage checks the whole map
  before it writes, writes the map file through a temporary file and a rename, and stages scripts and pictures so that
  a refused merge leaves the folder as it was. If wrong: none known.
- **MB-15 (the documents).** `docs/menu-agent/answer-format.md` for the three answer forms; these notes; and
  `docs/menu-maps/format.md` saying that lazymkv writes maps too. If wrong: none known.
- **MB-16 (the tries count as extra).** The 4 stored tries at `762b5dd` are built as well. A difference there is
  examined and reported, and is a failure of the proof only when the same rule decides one of the 18. If wrong: none
  known.
- **MB-17 (Python's spelling of a string).** A note that quotes a string spells it as Python 3's `repr` does: single
  quotes unless the text holds `'` and no `"`, a backslash before the quote in use and before a backslash, `\n`, `\r`,
  `\t`, and `\xNN`, `\uNNNN` or `\UNNNNNNNN` for a character Python does not call printable (the Unicode categories Cc,
  Cf, Cs, Co, Cn, Zl, Zp and Zs other than the space). If wrong: a rare character whose category differs between the
  two Unicode tables spells one note differently, which the proof would show; a note decides nothing.

### The execution rulings

Made on the owner's behalf while the plan was run. None has been ruled on by the owner. PF rulings were made before
or between tasks, MB-E rulings while a task was built, FR rulings on the findings of the whole-branch review.

- **PF-1 (a test dependency).** `lazymkv-tools` takes `lazymkv-core`'s `testsupport` feature as a development
  dependency by path, as `lazymkv-dev` does. `Cargo.lock` does not change by it. If wrong: none known.
- **PF-2 (test folders).** The platform crate's new tests make their folders the way that crate's other tests do. If
  wrong: none.
- **PF-3 (one staging).** The staging (scripts and pictures held back until the map is saved) is written once, in
  `menu_build/mod.rs`, and used by every stage. If wrong: none.
- **PF-4 (answers as bytes).** The three answer parsers take bytes and check the size on the bytes' length. A file
  that cannot be read is the caller's error, not a refusal from core. If wrong: one sentence where the trial's Python
  has two; no map depends on it.
- **PF-5 (which picture a check entry shows).** A check entry's label shot is the shot of the first claim that E0
  kept for that choice, not of the first claim in the raw answer, as the trial's runner had it. If wrong: the plan's
  interface between two tasks changed by one field and one parameter.
- **PF-6 (the wiring is the runner's).** An id counts as checked by a session only when it is a check entry, has a
  session and (but for Play) has a row in the checker's answer; else it is kept as `not checked`. A third reading
  counts only for a disputed id whose check session's label frame can be read. Guard lines count only for ids that
  need the guard. Replays are applied only to the ids the confirm reported as checked. If wrong: none; it is what
  the trial ran.
- **PF-7 (guard roles).** The roles the guard finds are the union of the role words found line by line, never across
  joined lines, in the plain reading when that holds any role, else in the inverted one. If wrong: none.
- **PF-8 (one more file).** The pure rules of the blind check are in a new `crates/core/src/menu/settle.rs`, not in
  `merge.rs`. If wrong: one more file than the plan lists.
- **PF-9 (what fails a replay run).** A run fails only when its log gives no effect or cannot be trusted (and, since
  FR-9, when its session did not run the map's script). A run whose log gives an effect counts by that effect
  whatever its exit code. An entry without a usable script is one failed run whatever runs were given. The trial's
  `replay.json` is not written. If wrong: a session that ended badly after reaching the film counts as a good
  replay, as it did in the trial.
- **PF-10 (what a failure leaves).** A failure at `explore` leaves no folder. A failure at a later stage leaves the
  folder as the last finished stage left it: a whole, valid map at a lower level. If wrong: a caller must delete a
  half-built folder before a second try.
- **MB-E1 (no `libc`).** The Unix open takes the non-blocking flag by its number on macOS and Linux, and no flag on
  other Unix systems. That keeps `Cargo.lock` at its one new line. If wrong: two fixed numbers in the code, and
  another Unix system has no guard against an open that waits. The product's system is Windows, which has its own
  guard.
- **MB-E2 (the system resolves links).** Whether a path lies inside a folder is decided by the system's own resolver
  on both sides, with one strict fall-back for a last part that does not exist yet. A first, hand-written resolver
  let a path through after 40 links and was removed. If wrong: a dangling link or a missing role folder reads as
  outside, where the trial's Python kept the claim with a note; both err to keeping a stream.
- **MB-E3 (two role-word finders).** The builder finds role words by Python's word edges, as the trial did. The
  engine's own finder is not touched, because nothing that exists may change. If wrong: on a label with an unusual
  character next to a role word the two can disagree; then a role choice is not selected, or a confirmed choice
  carries no role for the engine. Both keep the stream.
- **FR-1 (the build stays one call).** A failed build now returns its stage and the lines of the stages that
  finished. Splitting `build_all` into one call per stage, with the state between them, is left to pull request 2,
  which knows what its runner needs between the stages. If wrong: pull request 2 begins by moving about 80 lines,
  guarded by the wiring tests and the proof.
- **FR-2 (separate sessions).** A level is earned only by separate sessions. A replay session named twice, two ids
  naming one check session, a check or replay session inside the explorer's folder, and a session that is both a
  check and a replay are refused. If wrong: a runner with an unusual layout is refused. The 22 stored runs pass.
- **FR-3 (a missing folder is a failure).** A sessions folder or explorer's folder that does not exist fails the build
  at `explore` and makes no folder. Before, every claim was dropped and the build ended `BUILD ok`. If wrong: none
  known.
- **FR-4 (one log at a time).** The explorer merge reads a session's log once however many claims name it, and holds
  one parsed log at a time. Before, an answer of 400 claims could hold 400 parsed logs. If wrong: none known; the
  proof is unchanged by it.
- **FR-5 (a line that does not read).** A line of a log that has the shape of the last state, of a register or of a
  wait for a playlist, but whose numbers do not read, takes the effect away. Before, the line was passed over, so
  an earlier state could count as the last one. The trial's Python would read such a line. If wrong: a log with such
  a line gives no effect where the Python gave one, and the choice stays unconfirmed. No stored log has one.
- **FR-6 (one spelling of a string).** The notes' strings are spelled by the code the repository already had for
  Python 3.9's `repr`, not by a second copy. That is the trial's own Python, so the cost MB-17 names is smaller. If
  wrong: none known; the proof is unchanged by it.
- **FR-7 (key names are escaped).** A refusal that lists an answer's unknown key names writes a name with a
  character that is not printable in its escaped form. If wrong: none known.
- **FR-8 (no table for case folding).** `choice_key` keeps Rust's case folding. The 122 code points on which Python
  folds further are described under the known limits. If wrong: two claims the Python would have merged stay two
  choices, each needing its own evidence.
- **FR-9 (a replay ran the map's script).** A replay run counts only if its session's `script.txt` is the map's
  script byte for byte. If wrong: a runner that leaves no `script.txt` in a replay's folder earns nothing. All 282
  stored replay runs have it.
- **FR-10 (the link tests run on Windows).** The tests of the folder rule make their links on Windows too, and one
  uses a junction. They cannot be run on the Mac. If wrong: a failing Windows job at the first push, fixed then.
- **FR-11 (the temporary map file).** The map's temporary file is written inside the save's own staging folder. A
  backup by hard link, and refusing a map folder that holds a left-over staging folder, were not built: hard links
  are not sure everywhere a map folder may live, and later stages already keep the choice. If wrong: after a kill a
  map can name a file that is gone; nothing is confirmed from it.
- **FR-12 (only disk files on Windows).** The Windows file read refuses a handle that is not a disk file. If wrong: a
  compile error in the Windows job at the first push.
- **FR-13 (four things left as they are).** No retry around a rename on Windows, no smaller cap for label pictures,
  `--out` inside the sessions folder is not refused, and a byte-order mark is not accepted. Each is the developer's
  own input or something pull request 2's trial on Windows meets first. If wrong: a stage that fails for no good
  reason under a virus scanner, or a very large map folder.
- **FR-14 (the link swap stays).** A part of a checked path swapped for a link between the check and the open is
  still followed. It is held by two conditions, written under the known limits, that pull request 2 must keep. If
  wrong: a file of at most 1 MiB with one link, or a readable picture, from outside the sessions folder is copied
  into the user's own map folder, by a program that could already write above a session folder.
- **FR-15 (after the last review).** The review of the fix wave left five small findings and one remark. Two
  sentences of the documents and the remark were corrected with these notes. The other three are listed under the
  deferred findings. If wrong: none known.

## The rules as built

The trial's rules, as the code now has them. Each is a short list taken from the code's own comments. The rule's
number is the trial's and the plan's.

### The explorer merge (E0 to E7)

The explorer's answer names sessions; every effect comes from the named session's log, never from the answer's words.

- **E0 (what is dropped before the merge).** A claim is dropped, and counted, when the trial's merge would have
  refused it. The start is dropped when its script cannot be read. Play is dropped when its session is not inside the
  sessions folder, its script cannot be read, or its label has a problem; an exactly empty label becomes `[no text]`
  instead. A choice is dropped when its section holds a control or separator character or its session is not inside.
  A choice whose key (section and label) is new is also dropped when its label has a problem or its script cannot be
  read. A claim of a key already met is dropped only when it would fill a missing effect and its script cannot be
  read. The count is the choices dropped, plus one for Play and one for the start.
- **E1 (the start).** A start without a script takes the kept start's script, its passed notes and its seconds.
- **E2 (Play).** A Play without an effect takes the label, the script and the effect of the Play claim. A Play that has
  one gets a quirk when the claim's session gives another effect.
- **E3 (a new choice).** A claim with a key the map does not have becomes a choice at level `read` with the next free
  id, its script and its label picture. A claim without an effect still makes a choice, with a note.
- **E4 (a known key).** A claim of a key the map has fills the missing effect (with its script and picture) or the
  missing picture, or adds a quirk when its effect differs. Otherwise it changes nothing.
- **E5 (`differs_from_play`).** When Play's effect and a choice's effect are both there, the choice's flag is
  recomputed.
- **E6 (the answer's lists).** The answer's `not_mapped` and `quirks` are added, each once. A blocker that is not blank
  is added as the quirk `explorer blocker: ...`.
- **E7 (the save).** The whole map is validated before anything is written. The map, the scripts and the label
  pictures are then saved together, all or nothing. A merge that fails leaves the folder as it was.

### The blind check (C1 to C7)

A choice at level `read` rises to `checked` only when all seven hold. Play needs the first two. An entry not at `read`
is left as it is (`already checked`, `already replayed`). The first condition that fails keeps the choice at `read`
with its note.

- **C1 (the same script).** The check session ran the map's script, byte for byte.
- **C2 (the same effect).** The check session's log gives an effect, equal to the map's.
- **C3 (a picture).** A label picture can be cut from the check session: the whole half-size frame at the check's shot,
  with at least one lit pixel. (Play has none.)
- **C4 (one highlight, printed text).** The checker saw exactly one highlighted item, and its label printed as text,
  not as an icon.
- **C5 (the label).** The checker's reading agrees with the map's label; or the reader's third reading, which must be
  printed text, agrees with the label; or the checker's reading and the third reading agree with each other (then the
  label becomes that reading, unless another choice of the section would have it, which is a clash). The split keeps
  the label when the checker read the split word `on` under a heading that agrees with the label, and the third
  reading holds all four: it saw printed text, it reads a split word, that word agrees with the checker's reading, and
  the heading it was read under agrees with the label.
- **C6 (the heading).** When the role comes from the section's heading, the checker's or the reader's reading of the
  heading agrees with it.
- **C7 (the guard).** Every role word of the settled role text is among the roles text recognition found on the
  frame. With no lines, or no readable frame, none are found.

A level is earned only by sessions apart from the explorer's. Two ids that name one check session are refused before
anything is written, and the build refuses, at `check`, a check session inside the explorer's own folder. Sessions
are compared by their real paths, so two spellings of one folder are one session.

A third reading is asked for only for an id whose check is disputed: one highlight, printed text, and a reading that
does not agree with the label (or a heading that does not agree, when the role comes from the heading).

### The replays

- Each replay is a stored session folder and the exit code of its run. Running them is not done here.
- A run fails when its log gives no effect. Its reason is `exit N` when the exit code is not 0, else the log's own
  reason.
- A run counts only when its session ran the map's script: the session's `script.txt` must be the map's script for
  that id, byte for byte. A run whose log gives an effect but whose session has no such file, or another script,
  fails with the reason `another script`; a run without an effect keeps the reasons above.
- Every run names its own session. A session named twice, within one id or by two ids, is refused before anything is
  written. The build also refuses, at `replay`, a replay session inside the explorer's own folder and a session that
  is a check session too. Sessions are compared by their real paths.
- Runs that differ from each other are noted `replays differ`. Equal runs that differ from the map's effect are noted
  `replays give ...`. An entry without an effect takes the runs' effect.
- Fewer than 3 runs change no level. Only a `checked` entry becomes `replayed`, after 3 equal runs that give the map's
  effect.
- A choice that was `replayed` and fails now goes back to `checked` (the trial's ruling P1-6).
- An entry without a script, or with a script path the map format refuses, or whose script file is missing, is one
  failed run whatever runs were given.
- The build replays only the ids the confirm made `checked`, each with the runs the inputs give for it. An id without
  runs is left out, and so is an id in the inputs that was not checked.

## Known limits

- **The wiring reads like the runner's, not like its files.** The runner chose ids and sessions from its own run
  folder. Here the inputs file names them, so a wrong name gives a kept id, not an error, unless the name leaves the
  sessions folder (then it is a refusal at `confirm` or `replay`).
- **The reader's answer is read only when an id is disputed** and its label frame can be read. A bad reader answer
  that nothing needs is never noticed.
- **An empty list of runs counts as no runs.** An id with such a list is left out of the replays.
- **`made` is any object.** The inputs form does not check its keys, because the trial's real maps carry more than
  three.
- **Duplicate keys in the inputs file are not refused.** The last one wins, as the JSON reader has it.
- **No lock** (MB-9).
- **The level on the last line is read back from the file.** If the saved map cannot be read back (it cannot happen
  after a save that passed `validate`), the verb says so and exits 1.
- **Only paths that are absolute work in the inputs** (a path that is relative to the working folder is refused).
- **Exit codes are taken as given.** A replay that ended with a failing exit code after the film played still counts
  (PF-9); the exit codes are the inputs file's.
- **A dangling link reads as outside.** A dangling link or a missing role folder reads as outside the sessions
  folder, and a check session that is a dangling link fails the whole confirm stage, not only that choice (MB-E2).
- **A part of a checked path swapped for a link is still followed.** A part of an already checked path that is
  swapped for a link between the check and the open is still followed. In this design the disc's program writes only
  inside its own session folder and every read below a session folder is a guarded last part, so two conditions hold
  the line and pull request 2 must keep them: the contained folder is the session folder itself, never the role
  folder or the sessions folder; and a build starts only after every contained process of every session has ended.
  How it would be closed if ever needed: resolve the path again after the open and compare it with the open file
  (FR-14).
- **Every reparse point is refused on Windows.** A sessions folder inside a cloud-synced folder therefore reads as
  unreadable. The Windows half of the file reads has been read against its API but was first compiled by CI.
- **The guard against an open that blocks is on macOS and Linux only.** A named pipe put in a file's place cannot make
  the open wait there; other Unix systems have no such guard (MB-E1). Windows refuses a handle that is not a disk
  file (FR-12).
- **A session inside another session's folder is not refused.** The separate-session rules compare whole folders, and
  only the explorer's folder is tested for sessions below it. A replay session that is a folder inside another
  replay session or inside a check session passes. The names come from the inputs, which pull request 2's runner
  writes, so the runner must give every session a folder of its own.
- **The builder's role-word finder is not the engine's.** For commentary and audio description the engine finds a
  role only where the builder also does, so a disagreement can only leave a confirmed choice without a role for the
  engine, which keeps the stream (MB-E3).
- **`choice_key` folds case as Rust does, not as Python's `casefold`.** On 122 code points (ligatures, some Greek and
  Armenian forms and the like) two claims the Python would have merged stay two choices. It only ever separates, so
  each such choice needs its own check, guard and replays and nothing is confirmed on another's evidence (FR-8).
- **A kill in the middle of a save can leave debris.** It can leave a hidden `.merge-...` folder and a map that names
  a file that is gone; later stages then keep the choice (they fail closed), and nothing cleans the folder up (FR-11).
- **A virus scanner can fail a save on Windows.** A rename can fail while a scanner holds a freshly written file; the
  save is undone and the stage fails (FR-13).
- **Label pictures are copied at the frame's own size**, up to 4096 by 4096, so a session with very large frames
  makes a large map folder (FR-13).
- **A byte-order mark is refused.** An inputs file with a byte-order mark is refused as not JSON; `--out` inside the
  sessions folder is not refused (FR-13).
- **Memory.** Each stage holds one parsed session log at a time; a hostile 64 MiB log costs about 300 MiB while it is
  held.

## What the build found, and how it was checked

### What the private proof showed

The proof ran `lazymkv-dev menu build` on the stored answers and sessions of the trial's runs and compared each map
folder it made with the one the trial's Python made: the map file and every script by bytes, every label picture by
pixels, and the lists of files. The stored runs are the owner's private data, so only counts are given here. It was
run on the Mac, first on the code before the whole-branch review and again on the final code, with the same result.

- **The second run: 18 of 18 map folders equal**, at the first try. They hold 296 choices, 332 scripts and 296
  pictures. 63 entries are at `replayed` and 251 at `read`.
- **The 4 earlier tries (MB-16): 4 of 4 equal**, with 98 choices, 106 scripts and 98 pictures, 31 entries at
  `replayed`.
- In the 18 runs the blind check took 63 entries, relabelled 4, split 10 labels, and used 22 third readings in the 8
  runs that had a reader. The guard was needed for 40 entries and found the role word for 39. Nine entries were kept
  back: 8 as `label clash` and 1 as `role word not found`. Two claims were dropped, in 2 runs. One run ends at
  `select` with `no role choice`. The builds printed 88 lines and nothing on the error stream.
- The 22 runs hold 282 stored replay runs. None failed, none differed, each has the map's script, and no session is
  named twice (FR-2, FR-9).
- All 296 choices of the 18 runs have an effect; 247 differ from Play and 49 do not, as stored.
- No difference was found, so the plan's stop S1 was not reached.

What no stored run holds, so that only the tests with made-up data cover it:

- a failed replay, and a choice without an effect;
- these reasons for keeping an entry back: `another script`, `no effect`, `another effect`, `no label picture`,
  `not one highlight`, `no printed text`, `label read differently`, `third reading differs`, `heading read
  differently`;
- every refusal of hostile input: a link, a file with more than one link, a file over its limit, a path that leads
  out of a folder, a broken picture, an answer that is not of its form;
- everything on Windows. Only the Mac's target is installed where the build ran, so the Windows code was read
  against its API but is first compiled, and its tests first run, by CI after a push.

### The deferred minor findings

Small findings of the task reviews and of the last review that were left as they are. None changes what a map says.

- **Tests that could be stronger.** No test fails if the map's temporary file goes back to a fixed name in the map
  folder. One dev test that cannot make its link on Windows skips without a visible line. The tests of a named pipe
  swapped in and of a picture without its end cannot be made to fail on purpose. Four tests assert less than their
  names say: the hidden-subtitle case of the log reader, the nested arrangement of the writer, the second half of the
  heading test, and the refused merge, which is refused one step earlier than its name says. A few one-line refusals
  of the answer parser have no test of their own (a duplicate key, a tab in a name). No test covers the sentence for
  a saved map that cannot be read back, which cannot happen after a save that passed `validate`.
- **Code said twice.** The three stages' tests each have their own small kit. `is_space`, `truthy` and the step that
  drops marks exist in more than one file of core. `missing_parents` repeats a few lines of `create_map`. The relabel
  note is written by `serde_json` where the map's own writer would give the same text.
- **Small differences from the trial's Python that decide nothing.** `seconds_to_menu` with an exponent is spelled
  differently. The report of dropped claims is one number, not three. Play sorts after the choices in the list of
  kept entries. An effect whose audio number is beyond a signed 64-bit integer is passed over.
- **Platform corners.** The number of the non-blocking flag on Linux is wrong for three processor families lazymkv
  does not build for. A picture with extra packed data after its last row is accepted. A log whose open fails for a
  rare reason, such as too many open files, is reported as an unreadable log. `create_map` looks whether its parent
  folders exist before it makes them; it only ever removes empty folders it made itself.
- **Wording.** One doc comment in the dev crate breaks in the middle of a sentence. Two lines of code examples in
  `docs/menu-maps/format.md` that are older than this branch are over 120 columns.

### The whole-branch review

When the eight tasks were built and each had passed its own review, three reviewers read the whole branch, one each
for the rules in core, the file work, and the verb with the documents. They looked for what no task review could
see: hostile input, the places where two tasks meet, and what a reasonable user would expect.

- **Nothing Critical.** No way was found to confirm a stream wrongly, to read or write outside the folders, to leave
  a half-written map, or to print a label.
- **Six Important findings** (two of them raised by two reviewers each), all taken up in one fix wave: the explorer
  merge held every parsed log (FR-4); a session
  named for several replay runs, or the explorer's own session named as a check session, could earn a level (FR-2,
  FR-9); a missing sessions folder ended `BUILD ok` (FR-3); a failed build lost its stage and its lines (FR-1); the
  tests of the folder rule ran on Unix only (FR-10); and the known limits left out ten things these notes now say.
- **The small findings** were fixed in the same wave, or ruled on (FR-5 to FR-8, FR-11 to FR-14), or are listed above.
- **One more review** read the fix wave alone: every item was done and nothing Critical or Important was new. Of its
  five small findings two were corrected with these notes and three are listed above (FR-15).
- The reviewers judged the link swap of FR-14 not usable by a disc's program in this design, under the two conditions
  the known limits give. They read the Windows half of the file reads against the API's own source and expect it to
  compile; it has not been compiled.
- After the fix wave the proof was run again on the final code: 22 of 22 equal.

### The tests' counts

On the Mac, the whole workspace but for the text-recognition crate and the tests that need the real `mkvmerge`, the
same run as before this branch:

- before the branch (main `49c8d31`): 4373 passed, 0 failed, 5 ignored;
- on the final code: 4620 passed, 0 failed, 5 ignored. That is 247 more tests.
- By crate on the final code: `lazymkv-core` 2233, `lazymkv-dev` 493, `lazymkv-tools` 231, `lazymkv-platform` 107.
- The 49 shared menu cases are still 49, and nothing that existed before the branch changed what it does.
- `Cargo.lock` differs from main by one line: `png` among the dependencies of `lazymkv-tools`.
- The repository's own check for private names passes, and a private scan of every added line found no disc's name,
  no label of a real menu other than generic menu words inside made-up test data, and no host, share or user name.

Not run here: clippy and rustfmt (neither is installed on the Mac, and CI runs neither), and every test on Windows
and Linux, which CI runs after a push.
