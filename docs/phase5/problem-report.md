# Phase 5a, PU-11: the problem report

These are the notes of PU-11 (design, section 16.1), built on the branch `claude/problem-report-build`. The plan is
`docs/superpowers/plans/2026-12-27-problem-report.md` ("the plan"). The owner approved it on 2026-12-27 as it was: the
full form unless `--small` is given, one plain text file, of TMDb only the kind and the number, and a public GitHub
issue as the only place to send it.

What a user needs to know is in [What leaves your PC](../privacy.md#a-problem-report) and in
[CONTRIBUTING](../../CONTRIBUTING.md#ways-to-help).

## What was built

| Part | Where | What it does |
|---|---|---|
| `lazymkvctl report JOB [--small] [--to FILE] [--data DIR]` | `crates/ctl/src/report.rs` | Reads the job's folder without the engine, writes the file, tells the person what is in it. It opens no connection and never writes over a file |
| The two forms | `lazymkv_core::report`: `full_report`, `small_report` | Pure: bytes in, text out |
| The first net | `RULINGS` in `full.rs` (files), `TABLES` in `tables.rs` (JSON values), `lines.rs` (texts) | Lists of what may pass. Anything else stays out and is counted |
| The second net | `look.rs` | Searches the finished text for the names, folders and keys of this PC and for the shapes of paths, addresses and keys. A part with a hit is left out whole. It shares no pattern and no helper with the first net |
| `lazymkv-dev report open FILE --out DIR` | `crates/dev/src/cmd/report.rs` | Turns a full report back into a job's folder |
| `lazymkv-dev report replay FILE` | the same | Plans and decides the job again with today's rules, and compares |

Since pull request 4 of what to keep, the full form also holds each track's bytes and frames, which the rules now read,
and each title's `passes.json`. The small form holds neither.

Since pull request 6 (extras, 2026-12-29) a job's folder holds more:

| What | Full form | Small form |
|---|---|---|
| `left_out` of a title in `state.json` | goes in, as a sentence of lazymkv | stays out; the counts of titles count no extra |
| the `name` of an extra's role in the plan | taken out; TheDiscDB's answer, which the form holds, can still say it | stays out |
| the note `extra_left_out` | the word and its sentence go in | the word alone, among the notes |
| `filing.json` | stays out: it holds names of folders in the library | stays out |
| `<t>/found-header.json` (`found-mkvmerge.json` in an old job) | stays out: the header of a file that was in the library; its `.exit.json` goes in | only a failed call, as "ffprobe header" ("mkvmerge identify" in an old job) with its exit code |
| `<t>/extra-streamhash.txt` (since 2026-12-30) | stays out, as other measurements of the sound do; its `.exit.json` goes in | only a failed call, as "ffmpeg" with its exit code |
| `told_questions` | not in a report: it is in `drives.json`, which is not in a job's folder | the same |

The table of files in the plan is the table as built, with these differences: `<t>/rip-stopped-<n>.txt` and
`<t>/extract-stopped-<n>.txt` (a run that the engine stopped) go in like `rip.txt`, and of a failed remux only the lines
below go in. When a stand-in job writes a new file or a new field, a test fails until somebody gives it a row.

Since FFmpeg makes the finished files (2026-12-30), an old job is one that `mkvmerge` worked on, and the rows are these:

- **A copy that failed** has the part `<t>/remux-ffmpeg.txt.stderr`, when the exit code of the copy is not 0. Of what
  FFmpeg wrote it holds the last 20 errors (marked `[error]`, `[fatal]` or `[panic]`) and warnings, each without its
  paths and names, and then the counts of packets and bytes that FFmpeg read and wrote, which are numbers only. Its
  other info and verbose lines stay out without being counted. A line of any other form, or with a byte that is not
  UTF-8, stays out and counts as unknown. `remux-ffmpeg.txt`, how far the copy got, stays out. A copy that FFmpeg ended
  with 0 and that lazymkv still refused has no such part: the report says that it ended with code 0, and the job's
  message or the extra's note says why it was refused.
- **An old job** has `remux-mkvmerge.txt` instead, of which `mkvmerge`'s errors, warnings and progress go in, when the
  exit code is neither 0 nor 1.
- The headers `header.json` and `partial-header.json` and the result of the check, `copy-check.json`, go in. The
  pieces' listings are never kept, and only their `.exit.json` goes in.

`replay` ends with 0 when all that it could compare is the same, and with 1 when something differs or when a title that
has a recorded decision could not be decided again; 2 is an error. Its last line says what was compared and what was
not. It asks TMDb only with a token in `TMDB_TOKEN`, at most 100 times, and starts no program. A report can come from
anyone, so `open` writes only files that lazymkv makes itself, and refuses a report above 64 MB.

## Rulings

PR-R1 to PR-R13 stand in the plan. The owner ruled on PR-E1. The others were made while it was built, and the owner has
not ruled on them yet.

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| PR-E1 | The kept sound tracks keep their language, their group and the mark "original", and a season says whether it is closed. Without them a replay cannot check the choice of sound. The owner, 2026-12-28: "Keep the marks". | TMDb's original language can be worked out. TMDb's number is in the report anyway. |
| PR-E2 | MakeMKV's attributes pass by a list of their codes, not as they are (this replaces the plan's line in Task 2). Code 23, a title's date and time, never passes. | A code that a new MakeMKV adds shows as `[cut]`. |
| PR-E3 | Of a failed remux's last 20 lines only mkvmerge's own errors, warnings and progress go in: PR-R8 comes before PR-R6. Since 2026-12-30 this is for old jobs; of FFmpeg's the last 20 errors and warnings of the whole record go in, since its own report can fill the end. | A maintainer misses the other lines. |
| PR-E4 | The disc's own name excuses a hit only where it is a whole value (this narrows PR-R4). | A user called Dan can lose a part in which a sentence names the language `dan`. |
| PR-E5 | A title of TMDb with fewer than 8 characters, or made only of lazymkv's own words, is cut by the first net and not searched by the second. | Such a title rests on one net. |
| PR-E6 | MakeMKV's output that is not UTF-8 goes in with replaced letters, as the engine reads it. Any other such file stays out. Since 2026-12-30 only the lines that are not UTF-8 stay out of what FFmpeg wrote of a failed copy. | A name with replaced letters is searched in that form too. |
| PR-E7 | A cut's name that stands in TheDiscDB's answer passes as it is, since nobody typed it. | None seen. |
| PR-E8 | Fields of mkvmerge and ffprobe that no rule reads stay out without being counted as unknown. A test lists them. Since 2026-12-30 `mkvmerge`'s stand in old jobs only; `header.json` has a table of its own, and the same test lists its unread fields. | A field that a rule reads later is missing until it gets a row. |
| PR-E9 | A state, an event and an action have a row for each field, and no row for "all below". | A row more for each new field. |
| PR-E10 | In the small form "sure" speaks of the plan, also after a review, and a failed call stands there once. | A maintainer sees no count. |
| PR-E11 | Without a token, `replay` takes out only the lookups that TMDb had answered. A pending one was pending for the engine too. | None seen. |
| PR-E12 | A name in Chinese, Japanese, Thai or Korean and the like is searched without word borders. | A false hit costs a part. |
| PR-E13 | The screen shows at most five names of the disc, each cut to 60 characters, and how many more there are. | A person who reads only the screen misses the others. |
| PR-E14 | The check whether a name of the disc holds a name of this PC is loose, and only gives advice. When it finds nothing the command says nothing, since it can miss one. | One needless sentence. |
| PR-E15 | The first net cuts too much rather than too little: a sentence that holds `{tmdb-` or `{edition-` outside a path goes whole, and so does a MakeMKV message whose fixed text holds a path. | Some words of a sentence are missing. |
| PR-E16 | A file above 32 MB is not read. It is told as one that could not be read; one that would stay out anyway is only counted. The largest recorded job has 57 MB in all and no such file. | A maintainer misses that file. |

## Tests

- **Whole jobs.** `crates/fake-tools/tests/report.rs` runs the engine on stand-ins, fills the texts of the job's files
  with planted words that start with `Zq`, and searches both forms for them. It also replays the full form.
- **Every file and field has a row.** The same tests fail when a stand-in job writes one without.
- **Real tool output.** On the owner's Mac, two tests read the private recordings, whose files are laid out much like a
  job's. CI does not have them.
- **Real jobs, 2026-12-28.** On the mini PC the command made both forms of three jobs: a filed film, a filed TV disc and
  a film that was held. It took 0.2 to 5.4 seconds and changed nothing in the jobs. A search of the six files found no
  account name, PC name, folder, server, address, serial number, e-mail address or date. It says little about subtitle
  text, since those job folders held hardly any.
- **A replay of the three real reports.** With stand-in answers for TMDb the filed film and the TV disc replayed the
  same. The held film differed only where the disc's menu map and the library had decided, which no report holds, and
  the replay says so. Without a TMDb token all three differ, since TMDb's language and title are missing.

## Known limits

**What a reader can still learn**

- The full form shows every name on the disc, also a person's name on a disc made at home (PR-R3).
- MakeMKV's message numbers in the small form depend on the disc. Together with the versions and the changed settings,
  two small reports of one person could be linked, but only weakly.
- A name on this PC that stands in none of the searched places, such as a friend's name, is kept out only by the lists.
- lazymkv knows the name of the Windows account, not the person's full name. An account name that is one of lazymkv's
  own words, such as `Will`, that has one or two letters, or that has no letter is searched only in paths and in free
  text.
- When `settings.json` or `tmdb.json` is missing, half written or cannot be read, neither net knows the values in it.
  Paths and keys are still found by their shape.
- FFmpeg's errors and warnings are its own sentences, and so are `mkvmerge`'s in an old job. If one ever quoted a
  subtitle, that line would pass.

**What a maintainer does not get**

- The reason why a tool failed, when it stands only in the tool's own error output, but for a copy that FFmpeg ended
  with another exit code than 0. The exit code is there. In an old job from a PC in another language `mkvmerge`'s errors
  are not known as such and stay out.
- What a sentence says after a path, but for its error number. A rename that failed gives only `[cut]`.
- A disc that never got a fingerprint has no job, so it has no report.
- Mostly, the versions of ffprobe and ffmpeg (and of `mkvmerge`, in an old job). The engine checks each program once
  while it runs, and writes the version into a job only when that check falls in the job. None of the 22 jobs on the
  mini PC had one. The small form then says `null`.

**What a replay cannot show**

- It proves the rules and not the measuring of sound or the reading of subtitles (PR-R9).
- It does not know what the library held or what the menu map said. Such a job can differ in its name, its copy number
  or a dropped commentary. So can a whole-disc copy that fell back to a direct rip, and a single theatrical cut whose
  library folder held an edition.
- It is the same only while TMDb still says the same.
- A report leaves out whether agent mode was on. A replay takes it from the job's `passes.json`. Where a later answer or
  a late name made the menu map due after that file was written, the replay reads agent mode as off (what to keep,
  pull request 4).
- A value that does not fit its row on both sides is neither compared nor counted.

## Later work

- The note `title_left_out` (what to keep, pull request 2) already passes as a sentence. No job writes it yet.
- A button in the desktop app can call the same two functions.
