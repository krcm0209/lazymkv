# Phase 3, pull request 4: unsure discs

These are the notes of pull request 4 of phase 3, the draft pull request krcm0209/lazymkv#49, branch
`phase-3-unsure-discs`. It was cut at `d674c56` (main `67e73d5`, the plan `02dbba8` and the owner's answers to its
questions) and its code head is `a18cec6`. The design is `docs/superpowers/specs/2026-11-24-phase-3-design.md` ("the
design"), parts 6.2, 6.4, 6.5, 7, 8, 11, 12, 13 item 4 and 14.1, and the plan is
`docs/superpowers/plans/2026-12-04-phase-3-pr4-unsure-discs.md` ("the plan"). The notes of pull request 3 are
`docs/phase3/fix-after.md`, and those of pull request 2 are `docs/phase3/review.md`. These notes are written for the
owner and for whoever builds pull requests 5 to 7. "Ruling" below means a decision with its reason and its cost if it is
wrong. The plan's own rulings are named T34-R1 to T34-R21, and the rulings made while the work ran are named T34-E1 to
T34-E33. The work was recorded in a build ledger in the git-ignored folder
`.superpowers/sdd/2026-12-04-phase-3-pr4-unsure-discs/`; these notes carry everything of it that matters.

The owner approved the plan on 2026-12-05 with the recommended answer to each of its three questions, said "Yes, build
it" the same day, and said "Yes, push" on 2026-12-06. None of the rulings T34-E1 to T34-E33 has been ruled on by the
owner yet.

## What this pull request delivers

A film whose titles lazymkv cannot choose between is ripped as its few candidate titles, held once, and filed from the
owner's answers: which title is the film, which is a named cut, which is not wanted, and which film it is. A film
lazymkv could not identify is given its film from the terminal, by a number of a list, by a TMDb search, or by its TMDb
ID. The engine checks that film with TMDb before it takes the answer.

In more detail:

- **The mode rule of design part 8.1.** Below `auto_threshold`, a film with 1 to `direct_candidates_max` candidate
  titles (a new setting, default 4) and a TV plan with at least one title are ripped title by title (Direct mode), and
  are no longer sent to whole-disc copy mode. A film's candidate set is the plan's titles, and after the pick of each
  rival group in which spec 8.3's rule 3.4 could not pick, the other titles of that group still in the running.
- **The titles point.** The review document lists each ripped title of a film with its length, chapters, size, role as
  it stands and the path of its ripped file to watch. The owner answers each title: the film, a named cut, or not
  wanted. Decide then makes the plan again with the ripped titles' keys kept, and a title that is not wanted is left
  out of Decide, Remux and File, while its rip is kept.
- **The identity point.** The document lists the plausible results of the job's saved TMDb search. The owner picks one,
  searches TMDb by name with the new request `identity_search`, or types `movie <id>`. The engine fetches that film's
  record on a worker thread before it takes the answer; if TMDb does not answer, the answer is refused and nothing
  changes. The lookup chain carries the reviewed identity from then on.
- **TV discs.** A TV job that cannot be filed before phase 4 (`tv_unmapped`, or a title with no path) is ripped, held
  and kept. Its sheet says it can only be kept or discarded, the engine refuses an approval for it while its review
  document can be built, and the terminal
  asks only whether to discard it.
- **The relay and `compare-job`.** `lazymkv-dev plan` and `decide` take `--again FILE`, the job's `state.json`, so the
  relayed plan of a job with answers is made again from the same earlier plan, and `compare-job` compares like with
  like.

With it come the three items that pull request 3's notes left to this one ("What pull requests 4 and 5 take from this
one"):

- **the not-wanted-title rule**: when a title is no longer wanted, its filed file is deleted while it is still the job's
  own (the third filing rule of design part 7, T34-R15);
- **the two-title whole job** (T33-R16): a two-title job held at filing after its first title filed meets its own
  first file again;
- **another path by an answer**: a fix-after that renames a cut, or changes the film, files at the new path and deletes
  the job's earlier file.

### Task by task

Task 0 (the start) and Task 16 (these notes) make no code commit. The commits are listed by short hash and subject, from
`git log --oneline d674c56..a18cec6`. Each task is exactly one commit (T34-E1).

- **Task 0, start.** The base was checked (`67e73d5` is an ancestor of the branch, and `origin/main` had not moved), and
  a baseline whole run was made after the Mac's upgrade and a full rebuild: 3823 passed, 0 failed, 5 ignored (T34-E4).
- **Task 1, the setting `direct_candidates_max`.** It is declared between `auto_threshold` and `feature_min_minutes`,
  as spec 14 orders them, with no check: 0 is allowed. One line, the new key at its default, was added by hand to each
  of the eight characterisation files of `lazymkv-dev decide` (question 3). Commit `25c1855` "core: the setting
  direct_candidates_max".
- **Task 2, the mode rule and the candidate set.** `plan::mode` takes the plan's kind, the title confidence, the number
  of candidates and the settings (T34-R1). A film below the threshold in Direct mode lists its whole candidate set
  (T34-R2), and the plan's evidence names the count and the limit (sentences 24 and 25). The five stand-in tests that
  need a plan in copy mode set `direct_candidates_max` to 0. A test plans every recorded scan of the evidence clone when
  it is there. Commit `e617161` "core, engine: the mode rule of design part 8.1 and the candidate set".
- **Task 3, stand-in discs.** Four scenario folders: `movie-direct-rivals` (two rival titles, keys `t00-00800` and
  `t01-00801`), `movie-direct-no-identity` (no database names the film), `movie-direct-two-films` (two films of the
  disc's name) and `tv-direct-unmapped` (three episode-length titles with no episode map), and the whole-job program
  `engine_unsure.rs`. Commit `8f7b3d7` "tests: stand-in discs for unsure titles, unsure identities and unmapped
  episodes".
- **Task 4, a title that is not wanted, and the plan made again.** The plan gains the role `not_wanted`
  (`PlannedRole::NotWanted`) and `PlanInputs.earlier`, from which the plan is made again with every ripped title's key
  kept (T34-R5, T34-R6). `lazymkv-dev plan` and `decide` take `--again FILE`. Commit `fcbd099` "core, dev: a plan made
  again keeps the ripped titles, and a title can be not wanted".
- **Task 5, the review document shows the titles and the identity.** The document becomes `lazymkv review document v2`
  (T34-R16), with a title item per title of a film, the identity's list, and the sentence of a job that can only be
  kept or discarded. Commit `82a9c00` "core, engine: the review document shows each title and the identity".
- **Task 6, answers for titles and the identity.** `answers_of` and `check` take the title words and the identity, with
  the refusals of T34-R8, T34-R10 and question 1; `naming::cut_name` checks a cut's name. Commit `563d74b` "core:
  answers for which title is the film and which film it is".
- **Task 7, the engine takes title answers.** Decide makes the plan again when the saved answers change it, decides the
  wanted titles only, and Remux, VerifyFile, File, DeletePartialFile and the remux space check work on the wanted
  titles. A TV job that cannot be filed refuses an approval (sentence 19). Commit `dafb280` "engine: title answers are
  taken, the plan is made again, and a title not wanted is left out".
- **Task 8, the third filing rule.** After every wanted title is filed, File settles each title that is not wanted and
  has a filed file (T34-R15). A recorded path that is the final path of a wanted title of the job is never deleted.
  Commit `005a627` "engine: File deletes the filed file of a title that is no longer wanted".
- **Task 9, the lookup chain carries the reviewed identity.** `ChainInputs.reviewed` is read from the job's
  `review.json` and comes before a remembered identity (T34-R14). Commit `fd78bfb` "clients, engine: the lookup chain
  carries the reviewed identity".
- **Task 10, `identity_search`.** The new request and the worker that asks TMDb, in the new module
  `crates/engine/src/identity.rs` (T34-R13). Commit `40861ed` "core, engine: identity_search asks TMDb for a name and
  saves nothing".
- **Task 11, the engine takes an identity answer.** The record is fetched on a worker thread before the approval or the
  fix-after is taken, and saved with the job (T34-R11). Commit `5d385c5` "engine: an identity answer is checked with
  TMDb before it is taken".
- **Task 12, `lazymkvctl review` asks the titles.** Sentences 5, 6, 10 and 11, and the order of T34-R17. Commit
  `7bd22ce` "ctl: review asks which title is the film, a named cut or not wanted".
- **Task 13, `lazymkvctl review` asks which film it is.** Sentence 7, the search through the engine, and the pick by
  number. Commit `cd258e4` "ctl: review asks which film a job is and searches TMDb".
- **Task 14, the relay and `compare-job`.** The relay adds `--again <job folder>/state.json` after `--overrides` when
  both files exist (T34-E25), and three new `compare-job` tests find no difference. Commit `bb22d51` "engine: the relay
  hands the earlier plan on, and compare-job covers reviewed titles".
- **Task 15, whole jobs.** The two-title job held at filing, a second fix-after that renames a cut, the terminal over
  the test pipe for two editions and for an identity, and two restarts. Commit `4229dee` "tests: whole jobs through
  title and identity answers".
- **The fix wave after the final whole-branch review.** Three reviewers read the branch by area (core; engine; ctl,
  the relay and the tests). None found a Critical issue, and none found anything that can delete or damage a library
  file. One implementer fixed every item of the review, and one scoped re-review found every item addressed. Commit
  `a18cec6` "core, engine, ctl: the fixes of the whole-branch review". The items are listed under "The whole-branch
  review" below.

## How to use it

### `lazymkvctl review` on an unsure disc

```
review JOB [--all] [--json] [--answer ID=WORD ...] [--yes]
```

The command is the one of pull requests 2 and 3. It reads only documents of the format `lazymkv review document v2`
(T34-R16); an older engine's document gets exit 4 with `lazymkvctl: the engine's review document is not one this
version of lazymkvctl reads`.

- **What is asked, and in what order (T34-R17).** The identity, then the titles, then each wanted title's tracks, then
  collisions. A held job is asked its open points. With `--all`, and on a filed job, the identity and every title of a
  film are asked too. Enter keeps an item as it stands. A title answered "not wanted" is not asked its tracks, and no
  track answer is sent for it.
- **A title's question** (sentence 5):
  `title <key> is:  f the film   c a named cut   n not wanted     [Enter = <letter>]`. After `c` it asks
  `Name of this cut, 1 to 32 characters:` until the name is one a cut can have. The name is sanitised as an edition
  label is (path characters, control characters and hidden marks go), and a name that is empty or longer than 32
  characters after that is asked again.
- **The identity's question** (sentence 7):
  `Which film is this? Type a number from the list, a name to search TMDb for, or "movie" and a TMDb ID.     [Enter =
  leave it as it is]`. The terminal prints it as one line; it is wrapped here.
  - A number picks from the list last shown: the sheet's, then the latest search's first ten rows. A TV row gets
    `That is a TV show. lazymkv cannot file episodes yet, so only a film can be chosen.` (sentence 9). A number that is
    not on the list gets `That is not one of the choices.` and
    `To search TMDb for a name that is a number, add a word to it, or type "movie" and its TMDb ID.` (T34-E31).
  - `movie <id>`, in any case and with a whole ID above 0, is taken as typed; the engine asks TMDb about it when it
    takes the answer (T34-E24).
  - Any other text is searched with `identity_search`. The rows are printed as the sheet prints its list (sentence 3),
    and the question is asked again. `TMDb found nothing for "<text>".` and `TMDb did not answer (<why>).` are each
    followed by the question again (sentence 8).
  - A film typed or picked is always sent, also when it is the film the job already has (T34-E24).
- **Before `File it now?`** the answers are listed under `Your answers:`. A picked film reads
  `the film: <Title> (<year>), TMDb <id>`, and a cut reads `title <key>: the cut "<name>"`. When an approval would hold
  the job again, the guided review says so before the question, and its accepted line says it too (T34-E30), for
  three cases: an unanswered collision (`the file at <path>`, as in pull request 2), and the two below.
  `--answer ... --yes` does not say it.
  - `Not answered: which title is the film. Filing now would hold the job again.` when no title answer was given and
    two wanted titles share a final path; then `Accepted. The job will be held again until which title is the film is
    answered.`
  - `Not answered: which film this is. Filing now would hold the job again.` when the identity point is open, no
    identity was given, and a wanted title has no final path; then `Accepted. The job will be held again until which
    film this is is answered.`
- **The line that gives the answers again** is printed as before, with `identity=movie <id>` for a film. When an answer
  holds a character other than letters, digits, spaces and `. , - _ ( ) + =`, no line is printed, and in its place:
  `These answers hold characters a shell may change, so no line to repeat them is printed.` (T34-E28). The guided
  answers are sent as usual.
- **The one-line form.** The IDs are `<key> title` for a title (`title` alone on a job with one title) and `identity`
  for the film. The words are `feature`, `cut <name>` and `not_wanted` for a title, and `movie <id>` or a number of the
  sheet's list for the film. `--answer` is split at its first `=`, so a cut named `Cut=2` is kept whole (T34-E28). Once
  one title is named, every title the line does not name is sent as it stands. `--answer ... --yes` sends at once, and
  without `--yes` it prints the line that would send the answers.
- **Without a terminal and without answers**, a held job's sheet ends with sentence 11:
  `To answer it, run lazymkvctl review <job> at a terminal, or give --answer ID=WORD and --yes. An ID is "sub 9" or
  "audio 2" for a track, "title" for a title, "identity" for the film, and "collision" for a file already in the
  library.` A filed job's hint names "title" and "identity" too. A TV job's sheet ends with sentence 4 and no hint
  (T34-E23).
- **A TV job that cannot be filed** (T34-R10): the sheet, then only
  `Discard the job?  x discard the job   n keep it as it is     [Enter = n]` (sentence 10). `x` goes on to the discard
  question of pull request 2, which wants the word `discard`. `n`, Enter and the end of the input print
  `Nothing was changed.` and send nothing. A filed TV job is only shown.
- **Exit codes** are those of pull request 2: 0 once the engine has accepted, on "not yet", and when only the sheet was
  printed; 1 when the engine refused, a search included that it refuses for another reason than TMDb's silence; 2 on
  an argument error; 4 when no engine answered or it closed the connection.

### A guided review of two rivals

The names, IDs, sizes and paths are made up. What the owner types is on its own line after each question; the first
title's question is answered with Enter.

```
$ lazymkvctl review made-up-1
Held since 15 Jan. Identified by TMDb (0.90). One point needs your answer.

1. Titles: lazymkv cannot tell which title on the disc is the film.
   Several titles look alike, or the likeliest one runs far from the film's length.
   Titles t00-00800 and t01-00801 would be filed as one file.
   Say which is the film, name the other as a cut, or mark it not wanted.

   title t00-00800   1:58:42   24 chapters   40.0 GB   the film
   To watch: S:\staging\made-up-1\rip\t00-00800\title_t00.mkv
   title t01-00801   2:14:06   28 chapters   45.2 GB   the film
   To watch: S:\staging\made-up-1\rip\t01-00801\title_t01.mkv

   As it stands: title t00-00800 the film, title t01-00801 the film.

Files as: M:/Movies/Made Up (2000) {tmdb-900100}/Made Up (2000) {tmdb-900100} - 2160p.mkv
Files as: M:/Movies/Made Up (2000) {tmdb-900100}/Made Up (2000) {tmdb-900100} - 2160p.mkv

title t00-00800 is:  f the film   c a named cut   n not wanted     [Enter = f]

title t01-00801 is:  f the film   c a named cut   n not wanted     [Enter = f]
c
Name of this cut, 1 to 32 characters:
Extended Cut
Your answers:
  title t01-00801: the cut "Extended Cut"
File it now?  y yes   n not yet   x discard the job     [Enter = n]
y
To give these answers again without the questions:
lazymkvctl review made-up-1 --answer "t01-00801 title=cut Extended Cut" --yes
Accepted. The job is queued to file; watch it with: lazymkvctl watch
```

Both titles stand as the film, so both would be filed at one path: that is part of the titles point, never a collision
item (T34-R9). Naming one title sends the other as it stands, so the request holds the film for `t00-00800` and the cut
for `t01-00801`. The plan is made again with title confidence 1.00, and the job files two editions in the folder
`Made Up (2000) {tmdb-900100}`: `Made Up (2000) {tmdb-900100} - 2160p Theatrical Cut.mkv` and
`Made Up (2000) {tmdb-900100} - 2160p Extended Cut.mkv`. With Enter at both title questions and `y`, the terminal
prints `Not answered: which title is the film. Filing now would hold the job again.` before `File it now?`, and the
engine holds the job again with `path_collision`.

### A guided review of a job with no identity

No database named the film, and the job's saved TMDb search of the disc's own name found nothing. The owner searches
for a name, tries the TV row, and picks the film.

```
$ lazymkvctl review made-up-2
Held since 15 Jan. Identified by no database (0.00). One point needs your answer.

1. Which film: lazymkv could not tell which film this disc holds.
   Neither the disc's name nor the film databases named it.

   TMDb gave no result for the disc's own name.

   As it stands: not known.

Which film is this? Type a number from the list, a name to search TMDb for, or "movie" and a TMDb ID.     [Enter =
leave it as it is]
made up film
1. film   Made Up Film (2001)   TMDb 900007
2. TV show   Made Up Film (2003)   TMDb 900008
3. film   Made Up Film Again (2005)   TMDb 900009
Which film is this? Type a number from the list, a name to search TMDb for, or "movie" and a TMDb ID.     [Enter =
leave it as it is]
2
That is a TV show. lazymkv cannot file episodes yet, so only a film can be chosen.
Which film is this? Type a number from the list, a name to search TMDb for, or "movie" and a TMDb ID.     [Enter =
leave it as it is]
1
Your answers:
  the film: Made Up Film (2001), TMDb 900007
File it now?  y yes   n not yet   x discard the job     [Enter = n]
y
To give these answers again without the questions:
lazymkvctl review made-up-2 --answer "identity=movie 900007" --yes
Accepted. The job is queued to file; watch it with: lazymkvctl watch
```

The question is one line on the terminal; it is wrapped here. The search saved nothing. The engine answers the
approval only after TMDb has given film 900007's record. Had TMDb not answered, the command would have ended with
`lazymkvctl: TMDb did not answer (<why>), so movie 900007 could not be checked; nothing was changed` and exit 1, with
the job still held as it was. Once the record is saved, Decide makes the plan again with the identity step `reviewed`
at 1.00, and the job files in the folder `Made Up Film (2001) {tmdb-900007}`.

### What the engine checks before it takes the answers

`review_action` (`approve` or `refinalise`) is checked on the owner thread as in pull requests 2 and 3, and then:

1. **A request with no answer and no label** (`kept_or_discarded`): the job's document is built from its local files.
   A job that can only be kept or discarded is refused with `job <id> is a TV disc: lazymkv cannot file episodes yet,
   so it can only be kept as it is or discarded` (sentence 19). When the document cannot be built (no `scan.txt`), the
   request is taken as before and the job is held again (T34-E14), and `engine.log` gets `<id>: the review document
   could not be built to check the request: <error>`.
2. **A request with answers**: `read_answers` reads them first and refuses only a season answer:
   `this version does not take season answers yet`. Then the job's document is built; when it cannot be built (no
   `scan.txt`), the request is refused with `<scan.txt>: <reason>`. Otherwise `check` reads the answers, as item 3
   says.
3. `check` refuses, in this order: a job that can only be kept or discarded (sentence 19); any identity answer
   on a plan whose kind is TV (`which show this is cannot be answered on this sheet yet`, T34-E27); a TV identity
   (`lazymkv cannot file a TV show yet, so a TV identity is not taken`, sentence 17); a season answer (`which season
   this is cannot be answered on this sheet yet`, T34-E12); a title given episodes (sentence 12); a title the job did
   not rip (sentence 13); a title named twice; a title without a role once another has one (sentence 14); answers that
   leave no title to file (sentence 15); a cut without a name of 1 to 32 characters, and two titles that would be one
   file (sentence 16). The two-titles case covers two titles given the film, two cuts whose sanitised names are equal
   without regard to case, and a cut that names the theatrical cut beside the film (T34-R8).
4. An answer with an identity waits for TMDb. A worker fetches the film's record (T34-R11). A second `review_action`
   for the job meanwhile gets `job <id> is already being answered` (sentence 21). When the record comes, the job's
   state is checked again and the labels file is read; then `tmdb.json`, `tmdb-record.json` and the record's line in
   `lookup-status.txt` are written, then `review.json` and the labels, and the job waits for the file-phase slot. For
   a fix-after, the record waits in memory with the answers and is written at the slot's grant (T33-E19). After the
   record is saved, the job's lookup book is made again from the job folder (T34-E22). Refusals: `TMDb did not answer
   (<why>), so movie <id> could not be checked; nothing was changed` (no token included) and `TMDb has no movie <id>;
   nothing was changed` (sentence 18). A job discarded while TMDb is asked takes no answer.

`identity_search` takes `job` and `query`. An unknown job is refused first, then a blank name with
`identity_search needs a name to search for` (sentence 21, T34-E21). TMDb not answering is `TMDb did not answer
(<why>)`, a 404 is an empty list, and a panic of the worker is `the search could not be made: <text>`. The reply holds
every result of the first page, people left out; TMDb titles reach the terminal without control characters or hidden
marks (the review's A2). Nothing is saved or logged.

### What Decide and File do with the answers

- **The plan made again (T34-R6).** When the saved answers hold an identity or a title role, Decide makes the plan
  again from the plan the titles were ripped by, and posts it before it decides. Kept: every title with its key,
  order, length, size and source file; the mode, the kind, the notes and the season session. Made anew: the identity,
  its confidence and reasons, and the wanted languages. With title roles, the roles and edition names are the answers'
  and the title confidence is 1.00. An identity alone keeps the roles and the title confidence (T34-R7). The plan's
  evidence gains `the plan was made again after the rip: every ripped title keeps its key (phase 3 design, part 6.5)`.
  A restart and a fix-after need nothing of their own: the plan is made again at every Decide of such a job.
- **A title that is not wanted (T34-R5).** It keeps its key, record and rip. Decide clears its decision, removes
  `<job folder>/<key>/decide.json` and writes `<key>: not wanted; nothing is filed for it and its rip is kept` in
  `job.log` once per Decide (sentence 22, T34-E15). It gets no remux, no partial file and no path.
- **The third filing rule (T34-R15).** After every wanted title is filed, File settles each title that is not wanted
  and has a filed file. `job.log` says, for each case:
  - deleted while still the job's own: `<key>: the title is no longer wanted; deleted the file the job had filed for
    it, <path>` (sentence 23);
  - left, with the note `old_file_kept`, when it no longer matches, cannot be deleted, or its library root does not
    answer: `<key>: the title is no longer wanted; its filed file <path> was left where it is: <why>`;
  - gone: `<key>: the title is no longer wanted; the file the job had filed for it, <path>, is no longer there`, and no
    note (T34-E18);
  - at the final path of a wanted title of this run, never deleted: `<key>: its earlier path <path> now holds title
    <other key>'s file, so nothing is deleted`, and no note;
  - filed by an earlier version with no `in_library`: the file stays, and `job.log` says `... was left where it is: it
    was filed by an earlier version, whose record cannot show it is still the job's own`, with no note (the review's
    B4).
  The title's `filed` and `in_library` are then cleared in every case (T34-E16). A partial file left for such a title
  is deleted too (T34-E18).
- **A missing decision fails File before the library is touched.** The final paths of the wanted titles are gathered
  before any rename (the review's B1).

### A TV disc

A TV job whose plan has `tv_unmapped`, or a title with no path, is ripped title by title, held and kept (T34-R10). Its
sheet ends with `This is a TV disc. lazymkv cannot file episodes yet, so this job can only be kept as it is or
discarded. Its rip is kept.` (sentence 4). The engine refuses `approve` and `refinalise` for it while its review
document can be built; an empty request with no `scan.txt` is taken and the job is held again (T34-E14). A mapped TV
job whose titles have their paths is not touched. Which show a TV job is cannot be answered on the sheet (T34-E27).

### The relay and `lazymkv-dev`

`lazymkv-dev plan` and `decide` take `--again FILE`, a job's `state.json`. The earlier plan is used only when the
answers change the plan; otherwise the option changes nothing. The relayed `plan --job` and `decide --job` add
`--again <job folder>/state.json` after `--overrides` whenever both `review.json` and `state.json` exist (T34-E25).
`compare-job` on a job with a title that is not wanted prints `not compared: title <key> has no decide.json` for it,
then `compare-job: no difference`.

## The owner's answers to the plan's three questions (2026-12-05, "As recommended")

1. A TV show as the identity: (a) an identity answer must be a film. A TV result is shown in a search and refused when
   picked, with the reason.
2. Which other titles of a group are candidates: (b) only the titles still in the running when rule 3.4 failed, so a
   copy without chapters is not ripped.
3. The eight characterisation files: (a) one line, the new key at its default, is added by hand to each, and nothing
   else in them changes.

## Rulings

Each ruling has what was decided, why, and what it costs if it is wrong. The plan gives a cost for T34-R3, T34-R6,
T34-R7, T34-R8 and T34-R12 only; the others are stated as it states them. The execution rulings are taken from the
ledger. Where one ruling amends another, it is marked.

### The plan's rulings (T34-R1 to T34-R21)

- **T34-R1 (the mode rule).** `plan::mode` takes the plan's kind, the title confidence, the number of candidates and
  the settings. At or above `auto_threshold`: Direct. Below it: a TV plan with at least one title is Direct; a film
  with 1 to `direct_candidates_max` candidates is Direct; any other plan is Copy. `direct_candidates_max` is a whole
  number, default 4. 0 is allowed and sends every film below the threshold to copy mode. It has no upper check.
- **T34-R2 (the candidate set).** The plan's titles in the plan's order, and after the pick of each rival group in
  which rule 3.4 could not pick, that group's other titles still in the running, in title order (question 2). "Most
  likely first" is the plan's own order; no new ranking is built. A film in Direct mode below the threshold lists its
  whole candidate set in `Plan.titles`, so every candidate has a key, a rip, a probe and a decision. An added title has
  the role of its group's pick. A plan in copy mode lists its titles as before.
- **T34-R3 (two cases that were copy mode on purpose).** A film whose search identity is of the other kind, and a lone
  feature shaped like a play-all, are still held at 0.60; that hold used to send the disc to be copied whole. They now
  go by the mode rule as any plan does: they are Direct with the titles the plan lists, unless the film has more
  candidates than `direct_candidates_max`. If wrong: the titles ripped are not the ones wanted and the disc is
  needed again (`rip-again`). The other way fails every such disc until pull request 6.
- **T34-R4 (a plan in copy mode).** It still fails with the disc left in (design part 10). Its sentence no longer names
  phase 3: `the plan needs whole-disc copy mode, which this version does not have yet` (sentence 20). The five
  stand-in tests that use such a failure set `direct_candidates_max` to 0.
- **T34-R5 (a title that is not wanted).** The plan gains the role `PlannedRole::NotWanted`. Such a title keeps its
  key, its record and its rip. It gets no decision, no `decide.json`, no remux, no partial file and no path, and its
  size is not counted for the remux.
- **T34-R6 (the plan made again).** When a job's saved answers hold an identity or a title role, Decide makes the plan
  again with `PlanInputs.earlier`, the plan the titles were ripped by. What is kept and what is made anew is under
  "What Decide and File do with the answers". Making it again from its own result gives the same plan. The relay hands
  `lazymkv-dev plan` and `decide` the earlier plan (`--again`). A job with no such answer is not planned again. If
  wrong: a plan that differs between the engine and the relay shows as a difference in `compare-job`.
- **T34-R7 (an identity answer alone).** It does not run spec 8.3's rule 4 again: the title confidence stays, as
  `refresh_identity` leaves it when a lookup arrives late. If wrong: a film picked by hand whose runtime is far from
  the title's length is filed without a `title_ambiguous` hold. The sheet shows the length beside the question. Since
  phase 4b (PU-1), the length of a film the owner names is checked: a disc that holds under 75% of it is held once more,
  with `film_too_short`.
- **T34-R8 (what title answers may say).** A role is `feature`, `cut` with a name, or `ignored` (`not_wanted` on the
  terminal and the command line). `episodes` is refused (sentence 12). Once one title is given a role, every title of
  the sheet must have one. At least one title is wanted. A cut's name, sanitised as `naming::edition_label` sanitises
  it, has 1 to 32 characters; a longer name is refused, not cut. Refused too, since both would be one file: two titles
  given `feature`; two cuts whose sanitised names are equal without regard to case; and a cut whose name names the
  theatrical cut beside a title given `feature`. If wrong: an owner with a long cut name types a shorter one.
- **T34-R9 (two titles on one path).** A path that two titles of one job share is part of the titles point. It never
  gives a collision item, and the job cannot file while it lasts (`blocks_filing` already holds `path_collision`).
- **T34-R10 (a TV job that cannot be filed).** The design's two cases: a job whose plan is TV and that has
  `tv_unmapped`, or a title with no path. It is ripped, held and kept. Its document says that it can only be kept or
  discarded (sentence 4). The engine refuses `approve` and `refinalise` for it (sentence 19) while its review document
  can be built (T34-E14), and the terminal asks only whether to discard it. Before, an approval was taken and the job
  was held again. A mapped TV job that has its paths is not touched.
- **T34-R11 (an identity answer).** It is a film (question 1), given as `movie <id>` or as a number of the sheet's
  list. The engine always fetches its record on a worker thread before it takes the answer. The fetched record is
  saved as the job's `tmdb.json` and `tmdb-record.json`, and its line in `lookup-status.txt` is written, before
  `review.json`. For a fix-after, the record is held in memory with the answers and written with them when the job's
  turn to file comes (T33-E19). TMDb not answering, no token and an unknown ID each refuse the request, and nothing
  is changed.
- **T34-R12 (the list on the sheet).** The plausible results of the job's saved search, in the search's order, each
  with kind, title, year and TMDb ID. When none is plausible, the first five results of the saved search. A job with no
  saved search has no list. If wrong: wording only.
- **T34-R13 (`identity_search`).** One `/search/multi` request, its first page, people left out, no test of
  plausibility. The reply holds every result; the terminal prints the first ten. Nothing is saved or logged but the
  request's kind. As built, no line is written for a search at all.
- **T34-R14 (the lookup chain).** `ChainInputs` gains `reviewed`, read from the job's `review.json`. It comes before a
  remembered identity, so a round fetches and keeps the reviewed identity's record. Every refresh of a plan's identity
  passes it too. A round starts only for a job that waits for a lookup or was planned with one pending, so a job
  answered at the gate gets none; the rule is there for the rounds that can run.
- **T34-R15 (the third filing rule).** After every wanted title is filed, File settles each title that is not wanted
  and has a filed file: deleted if it is still the job's own; left with the note `old_file_kept` if it no longer
  matches or cannot be deleted; a line in `job.log` and no note if it is gone. The title's `filed` and `in_library` are
  then cleared. This is question 1 of pull request 3's plan, which the owner gave to this pull request.
- **T34-R16 (formats).** The review document becomes `lazymkv review document v2`: it has two new kinds of item. The
  terminal reads v2 only. `review.json` stays `lazymkv review v1`: `Overrides` does not change.
- **T34-R17 (what is asked, and in what order).** The identity, then the titles, then each wanted title's tracks, then
  collisions. A held job is asked its open points; with `--all`, and on a filed job, the identity and every title are
  asked too. Enter keeps an item as it stands. A title answered "not wanted" is not asked its tracks, and no track
  answer is sent for it.
- **T34-R18 (the characterisation files).** Question 3: one line added by hand to each of the eight files.
- **T34-R19 (the stand-in discs).** The two rivals have the same streams and no subtitle track, because one stand-in
  answer serves every remuxed file and the OCR stand-in hands its records out in run order. "The plan's reasons and the
  tracks' reasons together" is pinned in `core`, where it is built, not by a whole job.
- **T34-R20 (remember).** Nothing changes: `decision::remember` already stores title roles and the identity. A later
  job of the same disc plans by them and rips only the wanted titles. No whole job is added for it.
- **T34-R21 (wording).** No reading of a real sheet was planned; the two-cuts disc is read at acceptance (pull request
  7). The new sentences were listed in the plan for the owner to check with it.

### Standing rulings of the build

- **T34-E1 (one commit per task).** An implementer never commits. The controller has each task's work reviewed as a
  staged tree and commits once the review is clean, so each task is exactly one commit and none is amended or
  re-dated. Why: the plan's Global Constraints say so (as T33-E1). If wrong: a task's work sits uncommitted during its
  review; each staged tree's id was written in the ledger.
- **T34-E2 (one filter for cargo).** Task 6's focused run takes one test filter before `--`. Why: cargo refuses two. If
  wrong: nothing.
- **T34-E3 (Task 8's starting filings).** Each whole-job test of Task 8 starts from the filing its own bullet names;
  "the two filed editions of Task 7's first test" holds for the bullets that name no other. Why: the bullets are the
  more specific text. If wrong: nothing.
- **T34-E4 (the baseline's stall).** The first whole run after the Mac's upgrade had one failure,
  `a_1009_on_the_first_scan_switches_every_later_call_to_fallback_mmcp_xml` (`waited 40s for Ejected`), which passed
  three times alone in 0.65 s. It was counted as passed. Why: the code at the base is main plus two documents, and
  main's run was 3823 passed. If wrong: a real cause shows again; each later stall was written in the ledger (see
  "Tests").
- **T34-E7 (`--again` among the path flags).** `--again` is in ctl's `DECIDE_PATH_FLAGS` and its drift-guard test. Why:
  the guard fails otherwise, and the flag's value is a path. If wrong: nothing.
- **T34-E32 (three findings of the re-review parked), amended.** The scoped re-review found three Minor items in the
  fix wave, and they were not fixed in a second wave: (1) a mapped TV plan's sheet can say `One point needs your
  answer.` while nothing can be answered; (2) the B4 line can say a file "was left where it is" when that path now
  holds a wanted title's new file; (3) comments in the code cite the review's labels (`A1`, `B4`). (1) and (2) are
  under "Known limits". (3) was first to be reworded in a comment-only change; as amended on 2026-12-06 it is settled
  without a code change, by listing the review's items by their labels below. Why: the method allows one fix wave, all
  three are wording, none touches a file of the owner's, the repository's older comments cite review labels the same
  way, and a comment-only commit after the review would be an unreviewed change. If wrong: a mapped TV job's sheet
  promises an answer it cannot take until pull request 5, and a reader of the code opens these notes to follow a
  label.
- **T34-E33 (part 7 of the design amended).** Part 7 of the design gains one dated paragraph (the third filing rule as
  built), though the plan's list of parts leaves part 7 out. Why: its third rule said it "is built with pull request
  4" and named none of what was built. If wrong: one paragraph to cut.

### The execution rulings

- **T34-E5 (a TV plan with no title).** Such a plan is Copy by T34-R1; this ruling settles only its wording. It reads
  sentence 25's copy wording: `0 candidate titles (limit 4): whole-disc
  copy mode (6.3)`. Why: the plan's sentences give no TV form for it, and such a plan has nothing to rip either way.
  If wrong: the limit named does not apply to TV; wording.
- **T34-E6 (three error sentences).** `title <n> (<key>) of the earlier plan is not in the scan` (core),
  `<file>: the job has no plan to make again` and `<file>: plan: <error>` (`lazymkv-dev`). Why: each shows only on a
  scan or a file that is not the job's own, and an error needs a sentence. If wrong: wording.
- **T34-E8 (TMDb's empty answer).** `TMDb gave no result for the disc's own name.` is written only when the job has a
  saved search with no result; with no saved search the identity point has no list and no line about TMDb. Why: the
  plan's wording would print an untrue sentence on every job TMDb was never asked about, or did not answer for. If
  wrong: such a sheet says nothing about why there is no list; the question still offers a search.
- **T34-E9 (points that are not open).** `nothing is open here, and the film can still be changed.` and `nothing is
  open here, and each title can still be changed.`, for `--all` and a filed job. Why: they follow the existing
  sentence for tracks. If wrong: wording.
- **T34-E10 (a TV job's titles point).** It is present only when a reason raises it. Why: it has no item and nothing to
  say when not open. If wrong: a held TV job whose reasons raise no point reads `Nothing is open.` and ends with
  sentence 4.
- **T34-E11 (the case of a sentence, and a title's row).** Sentence 2 starts in lower case when it is the titles
  point's first sentence; a title's row reads `no chapters` and `1 chapter`, and leaves out a length or a size the scan
  lacks. Why: every reason sentence of a point starts in lower case after the point's name, and "0 chapters" reads
  worse. If wrong: wording.
- **T34-E12 (a season answer, and a title named twice).** `check` still refuses a season answer with `which season this
  is cannot be answered on this sheet yet`, and a title named twice with the existing `the answers name <id> twice`.
  Why: the old first line refused identity, season and titles together, and a season answer must not pass unchecked.
  If wrong: one sentence beyond the plan's list.
- **T34-E13 (a bad cut name).** `naming::cut_name`'s refusal is `a cut needs a name of 1 to 32 characters`; `check`
  and `answers_of` build sentence 16 with the title's number. Why: `cut_name` has no title to name. If wrong: nothing
  shown; the terminal asks sentence 6 again and never prints this refusal alone.
- **T34-E14 (an empty approval).** An approval or a fix-after with no answer is refused with sentence 19 when the job's
  document can be built and says it can only be kept or discarded; when the document cannot be built (no `scan.txt`),
  the request is taken as before. Why: refusing it broke two scripted tests whose jobs have no scan, and such a job is
  held again as in phase 2. If wrong: a TV job with a lost `scan.txt` takes an empty approval and is held again.
- **T34-E15 (sentence 22 per Decide).** It is written once per Decide, so a job decided twice logs it twice. Why:
  "once" in the brief is per Decide, and `job.log` is a log. If wrong: nothing.
- **T34-E16 (a record cleared when its file is left).** A title that is not wanted has its `filed` and `in_library`
  cleared also when its file was left with the note `old_file_kept`, whatever the cause. Why: the plan says "then
  cleared", and pull request 3 does the same for an earlier file it leaves (the record takes the new path, the note
  names the old one); keeping the entry would make the job's own-file rules (collisions, edition names) reach a file of
  a title the plan no longer has, which needs its own design. If wrong: after a library root that does not answer or a
  delete that fails, the file is still the job's own but no record names it, so a later fix-after cannot delete it, and
  a title brought back meets it as a collision; the note carries the path. The owner's open choice is under "For the
  owner to check".
- **T34-E17 (two titles that trade paths).** Title 0 goes from path A to B and title 1 from B to A. If File ends early
  after title 0 and before title 1, the retry holds the job with `path_collision`: A holds title 0's old file and no
  record names it. Why: a wanted title's final path is never deleted, and a safe guard cannot depend on plan order after
  a restart. If wrong: a hold the owner answers (replace moves the old file to the job's `replaced` folder), where the
  code before would have found A free. Nothing is deleted. No test covers it.
- **T34-E18 (the gone line, and a partial file).** The `Gone` line reads `<key>: the title is no longer wanted; the
  file the job had filed for it, <path>, is no longer there`, and File deletes the job's own partial file of a title no
  longer wanted (`<job id>-<key>.mkv.partial`) with one line in `job.log`. Why: the plan gave the first no wording,
  and T34-R5 says such a title has no partial file; a hold whose delete did not run can still leave one, which
  DeletePartialFile then passes over. If wrong: wording.
- **T34-E19 (a round with an unreadable `review.json`), amended by T34-E29.** It first ruled that such a round runs
  with no reviewed identity and writes a line in `engine.log` naming the file. Why: the brief mandated it, the round
  has no caller to refuse to, and the log line names the file. If wrong: a round after a damaged answers file fetches
  the remembered or searched record, and the owner sees it only in `engine.log` until Decide reads the same file and
  holds the job. T34-E29 replaced it.
- **T34-E20 (no swallowed answers file).** `refreshed_plan` gives an error for an unreadable `review.json` (the plan is
  kept and the caller's line says so). `refetch_stale` adds `<path>: <reason>; the lookup status was not written from
  this refetch` to its failures and leaves `lookup-status.txt` as it was, so Plan, Decide and the relay's refetch fail
  with that sentence when a copy is stale and the answers file is damaged. Why: no error is swallowed, and T34-R14. If
  wrong: an identity refresh that would have been harmless is skipped while the answers file is damaged.
- **T34-E21 (two open points of `identity_search`).** A blank name is refused by the engine (the job first, then the
  name), and a missing key by core's parser. A panic in the search worker answers `the search could not be made:
  <text>`. Why: the brief left both open. If wrong: wording.
- **T34-E22 (the lookup book after an identity answer).** After the record is saved, the job's lookup book is made again
  from the job folder (`restart::rebuild_book`), when an approval or a fix-after is taken. Why: without it, Decide's
  refetch of owed seasons could write the earlier show's record back over the film just answered; with it, the book and
  the files agree as after a restart, with no new rule. If wrong: a lookup the old book had answered is asked once
  more.
- **T34-E23 (three choices of the terminal).** A TV job without a terminal prints its sheet and no "To answer it" hint;
  the list of answers shows a cut as `the cut "<name>"`; a cut's name is sent as `cut_name` returns it. Why: the hint
  would send the owner to a request the engine refuses, and the other two keep the sheet's words. If wrong: wording.
- **T34-E24 (how a typed identity is read), amended by T34-E31.** A typed or picked film is always sent, also when it
  is the film the job already has (a filed job is then filed again). `movie <id>` needs a whole ID above 0, and
  anything else is searched as a name. A name of digits only is read as a list number. The answers list shows
  `the film: <Title> (<year>), TMDb <id>`. Why: core treats a confirmed identity as an answer, and sentence 7 says a
  number picks. If wrong: one needless re-filing when the owner retypes the film a filed job already has, and wording.
- **T34-E25 (`--again` for every job with answers).** The relay adds `--again` for every job that has `review.json`
  and `state.json`, track-only answers included, while Decide plans again only for answers that change the plan. Why:
  the developer tool reads `--again` only for such answers, so the output is the same, and the two older compare tests
  prove it. If wrong: a relayed plan of a track-only job could differ from the engine's if the tool's rule ever
  changes.
- **T34-E26 ("the film's file is untouched").** In `a_second_fix_after_renames_a_cut_and_moves_its_file` it is read as:
  same path, not moved, not deleted, not copy-labelled. The test asserts that and the `job.log` line of the replaced
  earlier file. Why: a fix-after files every wanted title again, by pull request 3's design, which this plan does not
  change. If wrong: the owner wanted a fix-after that changes only a cut to leave the film's file alone, which is a
  change to the fix-after itself.
- **T34-E27 (an identity answer on a TV plan).** The identity point of a plan whose kind is TV is not answerable, and
  `check` refuses any identity answer on it with `which show this is cannot be answered on this sheet yet`. Why: the
  owner's answer to question 1 says an identity must be a film, and a film on a TV plan cannot be undone (the next
  document would only offer a discard). If wrong: wording; a mapped TV job's show cannot be corrected until phase 4.
- **T34-E28 (the repeat line, and `--answer`'s `=`).** When an answer holds a character outside letters, digits, spaces
  and `. , - _ ( ) + =`, the client prints no line to paste and says `These answers hold characters a shell may change,
  so no line to repeat them is printed.`; with `--answer` and no `--yes` it prints `Nothing was sent. To send these
  answers, add --yes.` and that sentence. `--answer` splits at the first `=`. Why: no one quoting form is right for
  bash, PowerShell and cmd, and a wrong one sends another request or runs a command. If wrong: an owner whose cut name
  has an apostrophe gets no repeat line; the guided answers work.
- **T34-E29 (a round with an unreadable `review.json`), amends T34-E19.** A lookup round gives an error for an
  unreadable `review.json` and asks nothing, and `job.log` gets `the lookup round could not run: <job>/review.json:
  <reason>`. The `engine.log` line of T34-E19 is removed. Why: the final review showed the round does have that refusal
  route, and it matches T34-E20. If wrong: none known (no round runs today for a job with answers).
- **T34-E30 (an approval that will be held again).** In the guided review only, before filing, the client says
  `Not answered: ... Filing now would hold the job again.` and then the held-again accepted line for three cases: an
  unanswered collision (as before), titles left as they stand when two wanted titles share a final path, and an open
  identity left unanswered when a wanted title has no path. `--answer ... --yes` does not say it. It does not run
  `check` itself, and it does not ask the titles again after the engine's refusal (parked). Why: the first is the
  headline flow telling the truth in the form collisions already have; the second needs the guided loop rebuilt, too
  large for the one fix wave.
  If wrong: an owner who answers two titles as the film answers the tracks, is refused, and starts over.
- **T34-E31 (a number off the list), amends T34-E24.** A typed number that is not on the list last shown prints the
  not-a-choice line and `To search TMDb for a name that is a number, add a word to it, or type "movie" and its TMDb
  ID.` Why: searching a mistyped list number would swap the list under the owner. If wrong: wording.

### The whole-branch review

Three reviewers read `d674c56..4229dee` by area: core; the engine; the client, the relay and the tests. None found a
Critical issue, and nothing was found that can delete or damage library files. One fix wave settled every item below
(`a18cec6`), and one scoped re-review found each item addressed, with the three Minor findings of T34-E32. Comments in
the code cite some of these labels (T34-E32). Every other deferred minor finding of the task reviews was triaged
"leave" by its area's reviewer.

Core:

- **A1.** A mapped TV plan's identity point could be answered with a film, which left the job with no path and no way
  back. Now that point is not answerable, and `check` refuses any identity answer on a TV plan (T34-E27).
- **A2.** TMDb titles reached the terminal with control characters and escape sequences, and the list's row was
  written in two places. Now one constructor of a candidate drops them, and one function `identity_row` writes the row.
- **A3.** A title's standing cut name taken from the plan was not passed through `edition_label`, so `check` could
  refuse a title the owner never touched. Now it is.
- **A4.** `naming::cut_name` let zero-width and direction marks through, so a cut's name could be invisible. Now it
  drops them.
- **A5.** The doc line of `direct_candidates_max` said 0 sends every job to review. Now it says 0 sends every film
  below the threshold to copy mode.
- **A6.** A comment line of 121 columns in `crates/core/src/ipc.rs`. Rewrapped.
- **A7.** Missing core tests: the earlier plan's title that the scan lacks, the wanted languages made anew from a new
  identity, three titles on one path, and an identity with title roles together. Added.

The engine:

- **B1.** File built the wanted titles' final paths with `.ok()`, which dropped a title whose decision was missing. Now
  a missing decision fails the step before any rename.
- **B2.** A lookup round with an unreadable `review.json` ran without the reviewed identity. Now it asks nothing and
  `job.log` says why (T34-E29).
- **B3.** An approval whose document could not be built dropped the build error silently. Now `engine.log` gets
  `<id>: the review document could not be built to check the request: <error>`, and the request is still taken
  (T34-E14).
- **B4.** A title no longer wanted that was filed before `in_library` existed lost its record with no line. Now its file
  stays and `job.log` names it (`it was filed by an earlier version, whose record cannot show it is still the job's
  own`).
- **B5.** A comment line of 121 columns in `crates/engine/src/owner.rs`. Rewrapped.
- **B6.** The engine's search reply now builds its rows with core's constructor of A2.

The client:

- **C1.** `--answer` split at the last `=`, and the repeat line put answers in double quotes a shell may expand. Now
  `--answer` splits at the first `=`, and an answer that is not plain gets no repeat line (T34-E28).
- **C2.** The client said "queued to file" for an approval the engine would hold again (titles left as the film, an
  open identity left as it is). Now the guided review says so before and after, as for collisions (T34-E30).
- **C3.** A name of digits only was read as a list number with no hint. Now a number off the list says how to search
  for such a name (T34-E31).
- **C4.** The client's search rows use core's `identity_row`.
- **C5.** No client test of a cut name made only of path characters. Added: it is asked again.
- **C6.** An orphan comment line in `crates/dev/src/cmd/plan.rs`. Joined.

The tests:

- **D1.** No test sent an identity and title roles in one request. Added a whole job that files two editions of the
  answered film.
- **D2.** No test of a title no longer wanted whose library root does not answer. Added: the file stays byte for byte,
  with the note, and the record is cleared.
- **D3.** The unmapped TV test read "no path" as true also for a title with no decision. Now it expects the decision.
- **D4.** Two tests of `engine_ipc.rs` had names saying title answers wait for a later version. Renamed to what they
  test.
- **D5.** Two helpers were written twice (`remuxes_of`, and the rivals' `mkvmerge` answers). Now each is in
  `common/mod.rs`. The two `remuxes_of` were found to count the same spawns.
- **D6.** `identity_search_says_when_tmdb_does_not_answer` did not check that nothing was saved. Now it does.

## The decided items

Where each part of the design is built, with the plan's row for each and the test that pins it.

| The design (part 13, item 4, and what earlier pull requests left) | Task | The test that pins it |
|---|---|---|
| The mode rule and its setting (8.1) | 1, 2 | `the_mode_rule_follows_design_part_8_1` |
| Ripping a candidate set (8.2) | 2, 3 | `two_rivals_are_both_ripped_and_the_job_is_held_once` |
| TV discs in phase 3 (8.5) | 2, 3, 5, 7, 12 | `an_unmapped_tv_job_refuses_an_approval_and_keeps_its_rips` |
| The titles point (8.3) | 4 to 7, 12 | `two_rivals_assigned_as_the_film_and_a_cut_are_filed_as_two_editions` |
| The plan made again, keys kept (6.5) | 4, 7, 14 | `making_the_plan_again_twice_gives_the_same_plan` |
| A title no longer wanted (7) | 8 | `a_filed_cut_marked_not_wanted_has_its_file_deleted` |
| The identity point (8.4) | 5, 6, 11, 13 | `a_job_with_no_identity_is_given_one_and_filed` |
| `identity_search` (8.4, 11) | 10, 13 | `identity_search_returns_tmdbs_results_and_saves_nothing` |
| The reviewed identity in the lookup chain (8.4) | 9 | `the_reviewed_identity_is_fetched_before_the_remembered_one` |
| The two-title job held at filing (T33-R16) | 15 | `a_two_title_job_held_at_filing_meets_its_own_first_file` |
| Another path by an answer (pull request 3's notes) | 8, 15 | `a_second_fix_after_renames_a_cut_and_moves_its_file` |

The design's two endings of pull request 4 (part 13 item 4) are
`two_rivals_assigned_as_the_film_and_a_cut_are_filed_as_two_editions` and
`a_job_with_no_identity_is_given_one_and_filed`, both in `crates/fake-tools/tests/engine_unsure.rs`. An identity and
title roles in one request: `an_identity_and_title_roles_in_one_answer_file_two_editions_of_the_answered_film`. A
changed identity moves a filed file: `a_filed_jobs_identity_is_changed_and_its_file_moves`. The terminal over the test
pipe: `review_over_the_test_pipe_files_two_editions` and `review_over_the_test_pipe_gives_a_job_its_identity`
(`crates/fake-tools/tests/ctl_engine.rs`).

## For the owner to check

1. **None of T34-E1 to T34-E33 has been ruled on.** The ones worth your eye change behaviour: T34-E14, T34-E16,
   T34-E17, T34-E24 with T34-E31, T34-E26, T34-E27, T34-E28 and T34-E30.
2. **An open choice in T34-E16.** Today a title that is not wanted loses its record (`filed` and `in_library`) even when
   its file could not be deleted (a library root that did not answer, or a delete that failed). The other way: clear
   the record only when the file was deleted, was gone, or no longer matched the record. Then a later fix-after could
   still delete it, and a title brought back would not meet it as a collision, but the job's own-file rules would reach
   a file of a title the plan no longer has, which needs its own design.
3. **Sentences chosen by the builders, not by the owner:**
   - `0 candidate titles (limit 4): whole-disc copy mode (6.3)` on a TV plan with no title (T34-E5);
   - `title <n> (<key>) of the earlier plan is not in the scan`, `<file>: the job has no plan to make again` and
     `<file>: plan: <error>` (T34-E6);
   - `nothing is open here, and the film can still be changed.` and `nothing is open here, and each title can still be
     changed.` (T34-E9);
   - lower case after a point's name, `no chapters` and `1 chapter` (T34-E11);
   - `which season this is cannot be answered on this sheet yet` (T34-E12) and `which show this is cannot be answered
     on this sheet yet` (T34-E27);
   - `a cut needs a name of 1 to 32 characters` (T34-E13);
   - `<key>: the title is no longer wanted; the file the job had filed for it, <path>, is no longer there`, and
     `<key>: the title is no longer wanted; deleted its partial file <path>` (T34-E18);
   - `<path>: <reason>; the lookup status was not written from this refetch` (T34-E20);
   - `the search could not be made: <text>` (T34-E21), and `the TMDb record could not be fetched, so nothing was
     changed: <text>` for a panic of the record's fetch;
   - `the film: <Title> (<year>), TMDb <id>` (T34-E24) and `the cut "<name>"` in the list of answers (T34-E23);
   - `These answers hold characters a shell may change, so no line to repeat them is printed.` and `Nothing was sent.
     To send these answers, add --yes.` (T34-E28);
   - the `Not answered:` and held-again lines of T34-E30, and the hint of T34-E31;
   - `<id>: the review document could not be built to check the request: <error>` in `engine.log` (B3);
   - `... was left where it is: it was filed by an earlier version, whose record cannot show it is still the job's
     own` (B4).
4. **The 25 sentences of the plan**, which the owner approved with it. Each is quoted above, and each is in the code as
   the plan words it, with the two changes ruled above: the second line of sentence 3 is written only after a saved
   search with no result (T34-E8), and sentence 2 starts in lower case when it opens a point (T34-E11).
5. **The design is amended.** Parts 6.2, 6.4, 6.5, 7, 8.1, 8.3, 8.4, 8.5 and 11 gain a short dated paragraph each
   where a ruling or an answer changed what they say (part 7 by T34-E33), and `docs/phase3/fix-after.md` gains one
   dated line that points here.

## Known limits

- **No real sheet was read (T34-R21).** The titles and identity sheets were read on stand-ins only. The two-cuts disc
  is read at acceptance (pull request 7).
- **A mapped TV plan's sheet can promise an answer (T34-E32).** Its identity point is not answerable, but the head line
  counts open points by their reasons, so the sheet can say `One point needs your answer.` and the hint to answer it,
  while the guided review asks nothing.
- **A misleading line for a title filed by an earlier version (T34-E32).** When such a title is no longer wanted and
  its old path now holds a wanted title's new file, `job.log` can say the earlier file "was left where it is". Nothing
  is deleted or overwritten.
- **`--answer ... --yes` still says "queued to file"** for an approval that will be held again for titles or the
  identity. Only the guided review warns (T34-E30).
- **The client does not ask again after the engine's title refusal (T34-E30).** An owner who answers two titles as the
  film answers the tracks, is refused, and starts over.
- **A TV job given `--answer ... --yes`** gets the engine's refusal (sentence 19); the client does not refuse it first.
- **The heading of a title's questions** (`Title <key> (files as <file>):`) still names the earlier film's file after an
  identity pick in the same review.
- **An approval writes `review.json` before the labels.** A failed label write leaves the answers saved. The order is
  the plan's and older than this pull request.
- **Two windows of an identity answer.** For an approval, if `review.json` cannot be written after the record's two
  files, the request is refused with that error, and the files name a film the plan does not until an identity is
  answered again. For a fix-after, if the record's files and the answers are written at the grant and `ReFinalise` is
  then not persisted, the files name the new film while the job stays filed (as pull request 3's parked finding).
- **A relayed developer-tool refetch** running at the very moment of an identity answer could write the earlier
  record back after it. This is the developer relay only, and the window is older than this pull request.
- **Tests that do not run everywhere.** `the_mode_rule_on_the_recorded_scans_planned_from_structure_alone` needs the
  private evidence clone, so it never runs in CI. On the Mac with the clone it planned 4 recorded scans: 4 Direct, 0
  Copy. A one-off run of `lazymkv-dev plan` over the 40 captured scans of the menu work, structure only, counts only,
  gave 40 Direct (35 films, 5 TV) and 0 Copy, where 8 of the 40 planned copy mode before the rule.
- **`compare-job`** is not run on a job with an identity and title roles together, nor after a fix-after that changes
  roles.
- **The stand-in rivals** have the same streams and no subtitle track (T34-R19), so a sheet with a titles point and a
  subtitles point together is pinned in `core` only.
- **T34-E17 has no test.**

The deferred minor findings of the task reviews that the final reviewers judged may stay:

- **Tests that could pin more.** No test of the search worker's panic, of a refinalise for a job being answered, of a
  forced shutdown while TMDb is asked, of an unreadable `results` reply, of the connection closing in a search, of the
  one-line preview with `identity=3`, of `NOTHING_WANTED` (`no title of this job is wanted`), of a status file of
  `refetch_stale` that names the reviewed film's record, or of a collision item of a title answered not wanted; the
  two "not remuxed" tests have no positive control; the order test counts subtitle answers; some client tests were
  written after the code; `engine_unsure.rs` waits on `settle()` where waiting for the line itself would be
  deterministic; a weak `unchanged` check and a slow wait in Task 15's tests.
- **Edges judged harmless.** `movie +5` and `movie 007` are taken as IDs, and an ID past `i64` is searched as text; the
  query goes to TMDb untrimmed; two cuts that name the theatrical cut in different words are not refused by `check`
  (the job is held at filing); a title answer on a mapped TV job is refused with sentence 13, which is untrue there
  (only a hand-made request reaches it); `standing_role` reads an unknown word as the film; `identity_fetched` answers
  `no_job` when its entry is missing; the plan made again keeps the usual work's mode sentence in its evidence; the
  guarded line says a path "now holds title X's file" even when X's placing then fails; no log line for a search.
- **Code shape.** `review_doc.rs` is about 4100 lines, `owner.rs` about 4400 and `review_cmd.rs` about 2800 (about 980
  not tests); the identity-reason test and a `reach` closure are written twice; `movie_id` repeats part of core's
  `identity_of`; `remember` merges `NotWanted` into the `Feature` arm; import orders (CI does not run rustfmt); a
  serde default on one of three new fields; some helpers of Task 15 repeat those of `engine_unsure.rs`; a line of
  `ctl_engine.rs` and two `COMMANDS` rows of `crates/dev/src/lib.rs` are over 120 columns.

## What pull requests 5 to 7 take from this one

Pull request 5 (failures):

- **Split `crates/ctl/src/review_cmd.rs`** in its plan, before season or episode answers are added: about 980 lines
  that are not tests at the head, with three modes in one `Session`. The final reviewer proposed a layout of seven
  parts (the module, the peer, the guided review, the identity, the one-line form, the discard, the tests).
- **The mapped TV plan's head line** (T34-E32, item 1), if it is not settled sooner.
- From pull request 3's notes, still open: recording the day of an early deletion.

2026-12-08: pull request 5 built these three (the split into seven files, the head line, and the day of an early
deletion) in krcm0209/lazymkv#51; its notes are `docs/phase3/failures.md`.

Pull request 6 (whole-disc copy):

- A film with more candidates than `direct_candidates_max`, or with none, plans copy mode and still fails with the
  disc left in (T34-R4, sentence 20). The five stand-in tests that set `direct_candidates_max` to 0 for that failure
  are to be brought to the copy mode it builds.

2026-12-09: phase 3's pull request 6 built copy mode, so such a film is copied, held and extracted, and moved the five
tests to copy mode as built (T36-R26); its notes are `docs/phase3/whole-disc-copy.md`.

Pull request 7 (acceptance):

- **The two-cuts disc** on the mini PC, and the owner's reading of its sheet (T34-R21; design part 14.2, item 2).
- `compare-job` on each filed job's own recording with its answers (design part 14.2), which also covers the known
  limit on identity and title roles together.

2026-12-14: pull request 7 ran the two-cuts item on `cuts-01`, a disc of the owner's collection, since none of the
recorded candidates planned two cuts with the database's answers; its sheet had an open identity point and no titles
point, the owner confirmed the disc's names for the cuts, and both filed as two versions of one film with no
`compare-job` difference. Both title answers equalled what stood and were dropped, so the known limit on identity and
title roles together stays (T37-E5, T37-R14); its notes are `docs/phase3/acceptance.md`.

Phase 4: season answers, episode roles and TV filing, and with them which show a TV job is (T34-E27).

Not tied to a pull request: main's test helper `filed_after_the_no_audio_hold` (`engine_file_phase.rs`) reads a job's
events right after its state and races the order in which the store saves them, so
`a_title_without_an_audio_stream_writes_an_empty_streamhash_txt_and_files` fails now and then under load; and
`tests/ocr_driver.rs` has no time limit of its own around the stand-in tool it runs (see "Tests").

## Tests

The whole run on the Mac (T33-E5 and T32-E2 of the earlier pull requests):

```
env CI=1 cargo test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- --skip real_mkvmerge
```

`cargo` here is the Mac's prefix: `env RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH"
LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`. The `--skip` filters out the layer-2 tests that need the
real `mkvmerge`, which the Mac does not have; this pull request adds no layer-2 test, so CI's layer-2 count of six is
unchanged.

| Stage | Passed | Failed | Ignored |
|---|---|---|---|
| The base, `d674c56` (Task 0, T34-E4) | 3823 | 0 | 5 |
| Task 1 | 3824 | 0 | 5 |
| Task 2 | 3833 | 0 | 5 |
| Task 3 | 3837 | 0 | 5 |
| Task 4 | 3848 | 0 | 5 |
| Task 5 | 3859 | 0 | 5 |
| Task 6 | 3874 | 0 | 5 |
| Task 7 | 3885 | 0 | 5 |
| Task 8 | 3896 | 0 | 5 |
| Task 9, after its fix round | 3903 | 0 | 5 |
| Task 10 | 3913 | 0 | 5 |
| Task 11, after its fix round | 3928 | 0 | 5 |
| Task 12 | 3939 | 0 | 5 |
| Task 13 | 3949 | 0 | 5 |
| Task 14 | 3954 | 0 | 5 |
| Task 15 (`4229dee`) | 3960 | 0 | 5 |
| The fix wave, the head `a18cec6` | 3988 | 0 | 5 |

Timing failures, each counted as passed after the test passed alone, as T34-E4 rules:

- the base: `a_1009_on_the_first_scan_switches_every_later_call_to_fallback_mmcp_xml` waited 40 s for `Ejected` in the
  first run after the rebuild;
- Tasks 5 and 7: main's `a_title_without_an_audio_stream_writes_an_empty_streamhash_txt_and_files` read the job's
  events before `DecisionDone` was there; its program passed 116 of 116 three times alone each time. The cause is the
  test helper's race named above.
- Task 9's whole run: Task 7's test `a_title_the_job_did_not_rip_is_refused` failed once on the same race (the store
  replaces `state.json` before it appends to `transitions.jsonl`). It was fixed in `engine_unsure.rs` only, and the
  program then passed 21 of 21 ten times.

During the fix wave, one whole run hung in `tests/ocr_driver.rs`, a file this branch does not touch: five of its tests
failed, and one waited on a stand-in tool process that never left the loader, so the run was stopped. The file passes
alone (11 tests), and the next whole run passed. The test has no time limit of its own; that is a follow-up outside
this pull request.

`Cargo.lock` did not change: no new crate.

New files:

- `crates/fake-tools/tests/engine_unsure.rs`: 42 whole jobs through unsure titles, unsure identities and unmapped
  episodes.
- `crates/engine/src/identity.rs`: the workers that search TMDb and fetch an identity's record, with their unit tests.
- The scenario folders `movie-direct-rivals`, `movie-direct-no-identity`, `movie-direct-two-films` and
  `tv-direct-unmapped` under `corpus/scenarios/`. Every value in them is made up.

New tests were also added to `engine_ipc.rs`, `engine_restart.rs`, `engine_file_phase.rs`, `compare_job.rs` and
`ctl_engine.rs` under `crates/fake-tools/tests/`, to `crates/dev/tests/plan.rs`, and to the unit tests of the crates
touched.

CI on the head `a18cec6` (run 47677099080) passed on the three systems:

- macos-latest: 3991 passed, 0 failed, 5 ignored;
- ubuntu-24.04: 4030 passed, 0 failed, 5 ignored;
- windows-latest: 4112 passed, 0 failed, 13 ignored.

The layer-2 smoke job on Windows passed with six tests, as since pull request 3. The other checks passed too: CodeQL,
the crate notices, the repository guards, the minimal FFmpeg build and the Windows package dry run. No run had to be
repeated, and the 40-second stall of pull request 3's first Windows run did not show. CI runs once more on the commit
of these notes, which changes documents only.
