# Agent mode, step 4: the map builder

These are the notes of step 4 of agent mode, first pull request, branch `claude/agent-mode-map-builder`. The plan is
`docs/superpowers/plans/2026-12-10-menu-agent-mode-map-builder.md` ("the plan"). The design is
`docs/superpowers/specs/2026-12-04-menu-agent-mode-design.md` ("the design"). These notes are written for the owner and
for whoever builds the second pull request of step 4. "Ruling" below means a decision with its reason and its cost if
it is wrong. The plan's own rulings are named MB-1 to MB-17. Rulings made while the build ran are named in their own
place below.

This is the first half of the notes: what the pull request delivers, how it looks, the owner's answers, the planner's
rulings and the rules as built. The parts that can only be written when the build is over are marked, each with one
line, and are filled in at the end.

## What this pull request delivers

A way to make a disc's menu map from answers and sessions that are already stored, with no agent and no disc. Given
the answer of an explorer, the answer of a checker, the answer of a reader, the lines text recognition read from the
label pictures, and the folders of the sessions they name, the builder makes a map folder. The same rules the trial
ran by hand now run as Rust code that can be tested.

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
- A stage that finds nothing to do prints no line: the check, the third readings and the guard never print one.

### Exit codes

| Code | Meaning |
|---|---|
| 0 | `BUILD ok`. |
| 1 | `BUILD failed at STAGE: REASON`. STAGE is `explore`, `select`, `check`, `guard`, `confirm` or `replay`. |
| 2 | A usage error, an inputs file that cannot be read or does not follow its form, or a `DIR` that exists. |

### What stays after a failure

- A bad or unreadable explorer answer fails at `explore` before anything is made. A failure inside the explore takes
  the folder away again, and the parent folders the build made.
- A failure at a later stage leaves the folder as the last finished stage left it. That is always a whole, valid map
  at a lower level, because every stage saves all or nothing (MB-14).
- A folder that existed before is never touched: the verb refuses it before it reads the inputs.
- A failure prints only its own line. The stage lines that were printed before are not printed, because `build_all`
  hands its lines back only when it succeeds (see "Known limits").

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
  both must be non-empty and equal.
  Python folds case by a longer table. If wrong: two readings that differ only by one of the rarer folds count as
  different, which is a miss and never a wrong role.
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
  examined and reported, and is a failure of the proof only when the same rule decides one of the 18.
- **MB-17 (Python's spelling of a string).** A note that quotes a string spells it as Python 3's `repr` does: single
  quotes unless the text holds `'` and no `"`, a backslash before the quote in use and before a backslash, `\n`, `\r`,
  `\t`, and `\xNN`, `\uNNNN` or `\UNNNNNNNN` for a character Python does not call printable (the Unicode categories Cc,
  Cf, Cs, Co, Cn, Zl, Zp and Zs other than the space). If wrong: a rare character whose category differs between the
  two Unicode tables spells one note differently, which the proof would show; a note decides nothing.

### The execution rulings

(to be written at the end of the build)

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
  label becomes that reading,
  unless another choice of the section would have it, which is a clash). The one word `on` under a heading that reads
  as the label is the split: the label stays.
- **C6 (the heading).** When the role comes from the section's heading, the checker's or the reader's reading of the
  heading agrees with it.
- **C7 (the guard).** Every role word of the settled role text is among the roles text recognition found on the
  frame. With no lines, or no readable frame, none are found.

A third reading is asked for only for an id whose check is disputed: one highlight, printed text, and a reading that
does not agree with the label (or a heading that does not agree, when the role comes from the heading).

### The replays

- Each replay is a stored session folder and the exit code of its run. Running them is not done here.
- A run fails when its log gives no effect. Its reason is `exit N` when the exit code is not 0, else the log's own
  reason.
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

- **Lines before a failure are not printed.** `build_all` returns its stage lines only when it succeeds, so a build
  that fails prints only `BUILD failed at STAGE: REASON`. The map folder shows how far it got.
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

## What the build found, and how it was checked

### What the private proof showed

(to be written at the end of the build)

### The deferred minor findings

(to be written at the end of the build)

### The whole-branch review

(to be written at the end of the build)

### The tests' counts

(to be written at the end of the build)
