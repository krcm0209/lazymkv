# An Honest Problem Report (PU-11) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `lazymkvctl report JOB` writes one readable text file about one job and sends nothing. A person can give the
file away without giving away their name, their paths, a key, subtitle text or TMDb's data, and a maintainer can replay
the full form of it.

**Architecture:** A pure module, `lazymkv_core::report`, turns the files of a job folder into a report. One table has
a ruling for every file a job folder can hold, and a second one for every value inside the JSON files; what has no
ruling stays out. A separate last look over the finished text then leaves out any section that still holds something
private. `lazymkvctl report` reads the folder itself, with no engine, and writes the file. `lazymkv-dev report` opens a
full report into a folder and replays the plan and the decisions.

**Tech Stack:** Rust (the workspace toolchain, `serde_json`), the stand-in tools of `crates/fake-tools`, GitHub
Actions.

**Spec:** `docs/superpowers/specs/2026-10-04-lazymkv-design.md` ("the spec"): PU-11 in section 16.1, sections 4.5 and
15. Beside it: `docs/privacy.md` (what leaves the PC), `CONTRIBUTING.md` (what a report asks for today).

## Global Constraints

- PU-11, word for word: "`lazymkvctl report JOB` writes a file and sends nothing. The full form can be replayed with
  `lazymkv-dev` and shows which disc it is; the small form can do neither. Neither holds a person's name, a path, a
  key, subtitle text or TMDb's data. `CONTRIBUTING.md` then asks for this file in place of the raw output."
- No new crate: `Cargo.lock` does not change. `core` stays pure: no file, no clock, no environment. Lines are at most
  120 columns. There is no clippy and no rustfmt, on the Mac or in CI.
- **Builds.** The owner wants few local builds. A task builds and tests only the crate it changes, with one target
  folder for the whole plan (the worktree's own; never one shared with another worktree):
  `env CI=1 RUSTUP_AUTO_INSTALL=0 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 PATH="$HOME/.cargo/bin:$PATH"
  LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo test -p CRATE --locked --offline`, written `CARGO test
  -p CRATE` below, always with the same flags. Whole runs are GitHub CI's, on the pull
  request, on all three systems. The target folder is deleted when the pull request is merged.
- Every test runs on stand-in or made-up jobs. Tests that read the private recordings skip without them and print
  counts only.
- The repository is public: no title of the owner's discs, no job ID, host, path or user name. Planted test values are
  invented and start with `Zq`. `scripts/phase0/check-names.sh` exits 0 before every commit.
- Commits are made by the controller, signed through the global git config, without agent attribution. A push, a pull
  request and a merge are asked of the owner by name.
- **Order.** Menu runtime step 3 edits `crates/ctl/src/lib.rs` and `main.rs`. Task 8 is the only task that touches
  `lib.rs`; it starts after step 3 is merged and the branch has main in it. Tasks 1 to 7 do not wait.
- **PU-5** changes how a job fails and may add states or files. Whichever lands second adds the rulings for them; Task
  6's tests fail until it has.
- No Mermaid diagrams. Text for users is in short plain sentences.

## Questions for the owner

1. **Which form does `report JOB` write when nothing else is said?**
   - (a) *Recommended:* the full form. Only the full form lets us find and fix the fault. The command says on the
     screen that the file shows which disc it is, and names `--small`.
   - (b) The small form, with `--full` for the other. Safer for a person who does not read, but most first reports
     would then be too thin to act on.
2. **One text file, or a zip of files?**
   - (a) *Recommended:* one plain text file. It opens in Notepad, all of it can be read from top to bottom, a part can
     be deleted by hand, and GitHub takes it as an attachment.
   - (b) A zip. Smaller, but a person must open many files to see what they give away, and it needs a new crate or our
     own zip writer.
3. **May the full form hold TMDb's number for the film or show?**
   - (a) *Recommended:* yes, the kind and the number only, such as `movie/603`. No title, date, running time or other
     text from TMDb. With the number, a maintainer fetches the record with their own token and the replay is exact.
   - (b) No. The report then holds nothing at all that came from TMDb, but a wrong choice of film can only be
     replayed after somebody looks the number up by hand.
4. **Where do people send the file?**
   - (a) *Recommended:* a public GitHub issue, and nothing else for release 0.1. The words beside it say that an issue
     is public and that the small form does not name the disc.
   - (b) Also a private way, such as an e-mail address. That needs an address you are willing to publish and to read.

**The owner's answer, 2026-12-27:** "Approve as is": the plan is approved, with (a) in all four, built by a fresh
subagent for each task and a reviewer after each.

The plan is written for (a) in all four. Another answer would change: 1, the default in Task 8; 2, Task 1's file
format; 3, the places below and the fetch in Task 7; 4, the words in Task 9.

The places of TMDb's number, for question 3: the plan's identity, its plausible results and its session's `show_id`;
`sessions.json`; `remembered.json`; the answers in `review.json` and `transitions.jsonl`; `lookup-status.txt`;
TheDiscDB's external IDs; and the note `compat_tag_omitted`. With answer (b) each of them is taken out.

## This plan's rulings

The rulings that were made while this was built, PR-E1 to PR-E16, are in `docs/phase5/problem-report.md`. PR-E2 changes
Task 2, PR-E3 narrows PR-R6, and PR-E4 narrows PR-R4.

- **PR-R1. What has no ruling stays out.** A file name that the table does not know is not read. A JSON value with no
  ruling is left out. The report counts and names what was left out (names of files, never their content).
- **PR-R2. Two nets, not one.** The first net is the tables: they decide what may pass. The second is the last look: it
  knows nothing of the tables, reads the finished text, and searches for the private values of this PC and for the
  shapes of paths, keys and addresses. It never repairs: a section with a hit is left out whole, and the report says
  so. So a mistake in the first net costs a section, not a secret.
- **PR-R3. The disc's own names pass in the full form.** The volume label, the name in the disc's own `bdmt` file,
  MakeMKV's names for the disc and its titles, and TheDiscDB's public record (MIT) say which disc it is, as PU-11 wants.
  A person's name could be in the label of a disc that they made themselves. So the command always prints the disc's
  name on the screen and says: use `--small` if it holds a name you do not want to give.
- **PR-R4. A private value that is also part of the disc's name is not a hit there.** The last look first blanks every
  whole appearance of the disc's own names, then searches. A user called `john` can report a disc labelled `JOHN_WICK`.
  The names of a network server and a share are searched only as part of a path, since a share is often called `video`.
  A user name that is also one of lazymkv's or MakeMKV's own words (`owner`, `video`) is searched only in paths and in
  free text.
- **PR-R5. MakeMKV's messages are built again from their fixed text.** `MSG:code,flags,count,"message","format",…`:
  the message is written anew from the format, with each parameter kept only when the table names it for that code and
  it has the expected shape. Every other parameter becomes `[cut]`. The format is MakeMKV's own fixed text.
- **PR-R6. Free text from the engine is cut, not trusted.** The job's `message` and the notes' `detail` are what a
  maintainer reads first, so they go in through `sentence` (Task 2): every path, quoted piece, address, date, known
  private value and TMDb title becomes `[cut]`. A final path holds TMDb's title and year, so a path is cut to the end
  of its line. The plan's evidence sentences stay out, since a replay writes them again; only the mark of a plan made
  again (`plan::REFRESHED_IDENTITY`) stays, because the comparison reads it.
- **PR-R7. Times are seconds since the job began.** No date and no time of day, also not inside a sentence.
- **PR-R8. Subtitle text can only be kept out by what is let in.** The program cannot know a line of dialogue when it
  sees one. So no file and no field that could hold such a line has a ruling that lets it pass: OCR results and
  everything that a tool printed while it worked on subtitles stay out. What goes in about subtitles is numbers: the
  recorded decision, and the time, length and size of each packet, read as numbers and written anew.
- **PR-R9. The replay uses the engine's own measurements.** Level files are too large and OCR text is never given, so
  `decide` is replayed with the `audio` and `subtitles` parts recorded in `decide.json`. The other facts that it needs
  are small and go in as numbers: the subtitle index, the packet times, the streams that were not read, and the sums of
  the audio tracks. A replay therefore proves the rules and not the measuring. The replay says so, and it also says
  that two things are not in a report: what the library held, and the disc's menu map.
- **PR-R10. Typed names stay with the person who typed them.** A cut's name typed on the sheet passes only when it is
  one of `KNOWN_CUTS` (Task 3). Any other becomes `Typed name 1`, `Typed name 2`, the same name the same number.
- **PR-R11. Other discs are not named.** A season session holds the fingerprints of the show's other discs. They become
  `disc-1`, `disc-2`, the same disc the same number in every section.
- **PR-R12. The small form is a fixed form, not a cleaned one.** It is not made by cutting the full form. Every value in
  it is one of lazymkv's own words, yes or no, a version, a MakeMKV message number, a tool's exit code, or a count in
  four steps (`0`, `1`, `2 to 9`, `10 or more`), so it has no field that could hold a title. Exact counts, lengths,
  sizes and times are left out, since together they can point at one disc in TheDiscDB.
- **PR-R13. A report is never an engine's job folder.** `lazymkv-dev` treats a folder with a `state.json` at its top as
  the engine's own and never fetches its TMDb copies again. So an opened report has that file as `engine/state.json`.

## What a job folder holds, and what happens to each file

This is the first table, `core::report::RULINGS`. "Full" says what the full form does. The small form reads only
`state.json`, `transitions.jsonl`, `settings.json`, `meta.json`, the version files, `*.exit.json` and MakeMKV's
output, and takes from them what Task 5 lists. "Test" names the task whose test holds the row. `<t>` is a title's
folder, `t<NN>-<source>`; `<n>` is a number.

| File | Full | How it is cleaned, or why it stays out | Test |
|---|---|---|---|
| `settings.json` | cleaned | numbers and switches pass; the four folders become `/report/movies` and so on; tool paths, the agent's command and the names of its variables stay out | 3 |
| `state.json` | cleaned | value by value; see Task 3 | 3 |
| `transitions.jsonl` | cleaned | the engine's own words; times by PR-R7; answers as in `review.json`; a cut last line is dropped | 3 |
| `meta.json` | cleaned | label, format, fingerprint, disc ID, counts; the time by PR-R7 | 3 |
| `nav/BDMV/META/DL/bdmt_*.xml` | cleaned | written anew with the one name that lazymkv reads | 2 |
| `scan.txt`, `rescan-<n>.txt`, `copy-scan.txt`, `copy-rescan-<n>.txt`, `<t>/rip.txt`, `<t>/extract.txt`, `backup.txt` | cleaned | line by line; messages by PR-R5; the drive's name, serial and address stay out; progress lines stay out | 2 |
| `mkvmerge-version.txt`, `ffprobe-version.txt`, `ffmpeg-version.txt` | cleaned | the program's name and version from the first line; the rest holds build paths | 2 |
| `*.exit.json` | in | three numbers | 3 |
| `thediscdb-hash.json`, `thediscdb-discid.json` | cleaned | the fields that lazymkv's reader knows; public data (MIT) | 3 |
| `lookup-status.txt` | cleaned | lines of the known shape; TMDb's number by question 3 | 2 |
| `tmdb-search.json` | cleaned | only `queries`, the disc's name as it was searched; no result | 3 |
| `remembered.json` | cleaned | the number, the titles' roles; typed names by PR-R10 | 3 |
| `sessions.json` | cleaned | numbers; other discs by PR-R11 | 3 |
| `review.json` | cleaned | the answers; typed names by PR-R10; the paths of collisions stay out | 3 |
| `<t>/rip-summary.json` | cleaned | result, label, profile, sizes; the staging path stays out | 3 |
| `<t>/mkvmerge.json`, `<t>/partial-mkvmerge.json` | cleaned | tracks, chapters, length; `file_name` stays out | 3 |
| `<t>/ffprobe-streams.json` | cleaned | the streams' technical values; `format.filename` stays out | 3 |
| `<t>/decide.json` | cleaned | the reconcile, audio, subtitle and decision parts; its copy of the settings and the plan, all paths and the hash of the subtitle text stay out | 3 |
| `<t>/subs/index.json` | cleaned | number, track, language, codec, two switches; the track's name as on the disc | 3 |
| `<t>/subs/sub-<n>.packets.json` | cleaned | written anew as `sub-<n>.packets.txt`, three numbers on a line; `open` turns it back | 2 |
| `<t>/subs-ocr/summary.json` | cleaned | only the streams that were not read, with the reason as a sentence | 3 |
| `<t>/streamhash.txt`, or a level folder's own when that is missing | cleaned | lines of the shape `<n>,a,MD5=<32 hex digits>` | 2 |
| `<t>/remux-mkvmerge.txt` | cleaned | only when that call failed: the last 20 lines through `sentence` | 2 |
| `tmdb.json`, `tmdb-record.json` | out | TMDb's data | 4 |
| `files.json`, and the leftovers `fingerprint.lazymkv-new/**`, `fingerprint.lazymkv-old/**` | out | not needed for a replay | 4 |
| `nav/**` other than the `bdmt` files, `menu-files/**`, `menu-files.lazymkv-new/**` | out | the disc's own files; not ours to publish | 4 |
| `job.log` | out | whole command lines with every path; the calls' numbers are in `*.exit.json` | 4 |
| `drive-list.txt`, `drive-list-<n>.txt` | out | the drives of the PC, with serials | 4 |
| `job.mmcp.xml`, `fallback.mmcp.xml` | out | lazymkv's own profile, known from its version | 4 |
| `*.stderr`, `*.timing.jsonl`, `*.makemkv-debug.txt` | out | free text with paths; debug output can hold a key | 4 |
| `<t>/evidence-mkvmerge.txt`, the rest of `<t>/subs/**` and `<t>/subs-ocr/**` | out | could hold subtitle text (PR-R8) | 4 |
| the rest of `<t>/audio-levels-20ms-*/**`, `<t>/streamhash-ffmpeg.txt`, `<t>/probe-summary.json`, `<t>/attempt-<n>/**` | out | large, or not read by the rules; an earlier attempt's result is in `state.json` | 4 |
| `review-labels.json`, `menu-agent.json`, `menu-agent-plan.json`, `menu-agent.stop`, `menu-map.json`, `menu-off.tsv` | out | paths, command lines, and free text written by an agent program | 4 |
| `*.lazymkv-tmp`, `*.partial`, `copy-scan.txt.new`, and any other name | out | half-written or unknown (PR-R1); named in the report's list, unknown names as `(1 unknown file)` | 4 |

The names that lazymkv's readers know but the engine never writes (`extract-summary.json`, `audio-labels.json`,
`subtitle-labels.json`, `notes.md`) are "any other name".

## What the person sees

The command prints this and nothing more (full form; the values are made up):

```
Wrote C:\Users\you\lazymkv-report-1f0c22aa-1.txt (212 KB).
It is about the disc "EXAMPLE_FILM". If that name says something you do not want to share, use --small.
Taken out: 14 paths and addresses, 2 names of this PC and titles from TMDb, 31 values that lazymkv does not know. Left
out: 23 files.
Nothing was sent. Open the file and read it before you give it to anyone.
```

The file starts with the same facts in plain words: what kind of report it is, that it shows which disc it is, what was
cleaned, which files were left out and why, and that any part from one `=====` line to the next may be deleted before
sending. Then come the parts. There is no hidden or packed content: what a person can read is all there is.

## Review Focus

1. **A user name or a share that is a common word or part of the film's name** (`john`, `Owner`, a share `video`). The
   report must still hold the scan, and the name must not come through as a name. Tests in Tasks 4 and 6.
2. **Paths in every spelling**: `\\server\share`, `//server/share`, `C:/Users/…`, a doubled backslash inside JSON, a
   space or `é` in the user name, the short form `ZQPERS~1`, and a final path with TMDb's title and year in it. None may
   come through. Tests in Tasks 2 and 4.
3. **A job that is still running**, so a file is half written, or grows while it is read. The report is written, and a
   broken file is left out and named. Tests in Tasks 3 and 8.
4. **A job that failed at the first step**, with only `settings.json`, `state.json` and `transitions.jsonl`. Both forms
   are written and say what is missing. Tests in Tasks 4, 5 and 7.
5. **A person who deleted parts of the file by hand, or whose browser or editor changed its line ends.** It must still
   open, and a replay must say what it lacks. Tests in Tasks 1 and 7.

## File Structure

| File | Holds |
|---|---|
| `crates/core/src/report/mod.rs` | the types, `full_report`, the first table (`RULINGS`) |
| `crates/core/src/report/text.rs` | the file format: write and read |
| `crates/core/src/report/lines.rs` | cleaning of the text files: MakeMKV output, versions, statuses, sentences |
| `crates/core/src/report/values.rs` | the second table, and cleaning of the JSON files |
| `crates/core/src/report/look.rs` | the private values and the last look |
| `crates/core/src/report/small.rs` | the small form |
| `crates/dev/src/cmd/report.rs` | `lazymkv-dev report open` and `report replay` |
| `crates/ctl/src/report.rs` | `lazymkvctl report` |
| `crates/fake-tools/tests/report.rs` | whole stand-in jobs, planted values, both tables complete |

---

### Task 1: The file format (sonnet)

**Files:**
- Create: `crates/core/src/report/mod.rs`, `crates/core/src/report/text.rs`
- Modify: `crates/core/src/lib.rs` (`pub mod report;`)

**Interfaces:**
- Produces:
  - `pub enum Form { Full, Small }`
  - `pub struct Section { pub name: String, pub text: String }`
  - `pub struct Report { pub form: Form, pub intro: String, pub sections: Vec<Section> }`
  - `pub fn write(report: &Report) -> String`
  - `pub fn read(text: &str) -> Result<Report, String>`

The format: the first line is `lazymkv report v1 (full)` or `lazymkv report v1 (small)`; the introduction follows up to
the first line of the form `===== NAME =====`; each such line starts a section; the last line is `===== end =====`. A
content line that starts with `=====` or with `\=` gets one `\` in front, and `read` takes one off. Line ends are `\n`;
`read` takes `\r\n` too and ignores a byte order mark.

- [ ] **Step 1: Failing tests** in `text.rs`:
  - `a_report_reads_back_as_written`: two sections, one with an empty text, one whose text holds the lines
    `===== scan.txt =====` and `\=x`; `read(&write(&r)) == Ok(r)`.
  - `windows_line_ends_and_a_byte_order_mark_change_nothing`: `write` with every `\n` replaced by `\r\n` and `\u{feff}`
    in front reads as the same report.
  - `a_section_deleted_by_hand_leaves_a_readable_report`: without the lines of one section the rest reads.
  - `a_missing_end_line_is_an_error_that_says_the_file_is_cut_short`.
  - `another_version_or_another_file_is_refused`: `lazymkv report v2 (full)` and `hello`.
  - `a_section_name_is_a_plain_relative_name`: `read` refuses `../x`, `/x`, `C:x`, `a\b`, `a//b`, an empty name and a
    name given twice. A name is one or more parts of `[A-Za-z0-9._-]` joined by `/`, and no part is `.` or `..`.
- [ ] **Step 2:** Run `CARGO test -p lazymkv-core report::text`. Expected: FAIL to compile.
- [ ] **Step 3:** Implement `write` and `read`.
- [ ] **Step 4:** Run it again. Expected: PASS. Commit: `report: one readable text file, written and read back`.

### Task 2: The text files, cleaned (opus)

**Files:**
- Create: `crates/core/src/report/lines.rs`

**Interfaces:**
- Consumes: nothing of Task 1.
- Produces:
  - `pub struct Cuts { pub paths: u32, pub names: u32, pub unknown: u32 }` (in `mod.rs`; what was taken out)
  - `pub fn makemkv(text: &str, cuts: &mut Cuts) -> String`
  - `pub fn sentence(text: &str, private: &[String], cuts: &mut Cuts) -> String`
  - `pub fn version(text: &str) -> Option<String>`
  - `pub fn lookup_status(text: &str) -> String`
  - `pub fn bdmt(text: &str) -> Option<String>`
  - `pub fn last_lines(text: &str, private: &[String], cuts: &mut Cuts) -> String`
  - `pub fn packets(json: &str) -> Option<String>`, `pub fn packets_back(text: &str) -> Result<String, String>`
  - `pub fn streamhash(text: &str) -> String`
  - `pub const CUT: &str = "[cut]"`

`makemkv`, by line:

- `CINFO`, `TINFO`, `SINFO`, `TCOUNT` pass as they are. *(Changed while it was built: an attribute passes only when its
  code is on a list. See PR-E2 in `docs/phase5/problem-report.md`.)*
- `MSG` is written anew by PR-R5 from this table; a code that is not in it keeps its number, flags, count and format,
  and all its parameters become `[cut]`:

  | Codes | Parameters that pass | Shape asked for |
  |---|---|---|
  | 1005 | 1 | the banner: letters, digits, space, `.`, `(`, `)`, `-` |
  | 2003 | 1, 2, 3 | 1: a phrase of letters, digits, spaces, `:`, `-`; 2: a path on the disc; 3: digits |
  | 3025, 3028, 3307, 3308, 3309 | all | digits, `H:MM:SS`, a disc file name, or a list of numbers with commas |
  | 4007, 4008, 4047 | all | digits, a time, or a phrase of letters, digits, spaces, `#`, `-` |
  | 5004, 5005, 5036, 5037 | all | digits |

  "A path on the disc" is `/BDMV/…`, `/VIDEO_TS/…`, `/CERTIFICATE/…` or `/AACS/…` in capitals, digits, `_`, `.`.
- `DRV` keeps its numbers; its three texts become empty.
- `PRGV`, `PRGC`, `PRGT` and any line that is none of these are dropped; the last kind is counted as unknown.

`sentence` replaces by `[cut]`, in this order:

1. each path: a drive letter with `:\` or `:/`, `\\`, `//`, or `/` followed by a first part and another `/`. The cut
   goes to the end of the line. A closing bracket or quote ends it only when its partner stands right before the path.
   One piece at the very end of the line stays: `(os error <n>)`. A path on the disc passes;
2. each piece in `"…"`, `'…'` or `` `…` ``; an apostrophe between two letters (`can't`) opens no piece;
3. each web address, e-mail address and IPv4 address, and each date with or without a time of day;
4. each of `private`, as a whole phrase, ignoring case. The caller puts the names of this PC in it, and TMDb's titles
   of every length, as TMDb writes them and as `naming::sanitise` does.

`version` gives `mkvmerge v96.0`, `ffprobe 9.0.2` or `ffmpeg 9.0.2` from the first line. `lookup_status` keeps lines of
the shape `<key> <word>` whose key is `dischash`, `discid`, `search`, `search-tagged`, `search-entry`, `season-<n>`,
`tmdb <kind>/<n>` or `tmdb-replaced <kind>/<n>`. `bdmt` gives a small XML with the one name `disc::bdmt_name` reads,
escaped. `last_lines` gives the last 20 lines, each through `sentence`.

- [ ] **Step 1: Failing tests** in `lines.rs`. The lines are made up, in the shapes of real ones:
  - `a_cleaned_scan_reads_as_the_same_disc`: for `corpus/scenarios/movie-direct/scan.txt` and for John Wick's pinned
    log of `corpus/thediscdb`, `disc::disc(&robot::parse(&makemkv(text)))` equals the disc of the text itself.
  - `every_reader_of_a_rip_gives_the_same_answer_after_cleaning`: over each `rip.txt` and `scan.txt` of
    `corpus/scenarios/`, `LineReader`'s `RunSummary` is the same before and after, apart from `drives`. It proves that
    the table above names every parameter that a rule reads.
  - `a_message_keeps_its_fixed_text_and_loses_a_path`: a `2018` line with `\\Zqnas\Zqshare\x.mkv` and
    `The network path was not found`. The number and the format are there; `Zq` is not.
  - `a_drive_line_keeps_no_name_and_no_serial`, `libredrives_line_keeps_no_drive_id` (1011),
    `the_debug_lines_parameters_are_cut` (1003, 1004).
  - `a_parameter_with_a_quote_or_a_comma_inside_stays_one_parameter`.
  - `progress_lines_are_dropped_and_a_line_of_no_known_kind_is_counted`.
  - `a_sentence_loses_paths_in_every_spelling`: one row for each spelling of Review Focus 2, a UNC path with spaces,
    a path in quotes, a path at the end of a line, and `/home/Zqperson/x`.
  - `a_final_path_takes_tmdbs_title_and_year_with_it`: `\\Zqnas\Zqshare\Zqtm (1999) {tmdb-1}\Zqtm (1999) {tmdb-1} -
    2160p.mkv could not be replaced: denied (os error 5)`, without quotes, gives `[cut] (os error 5)`; the same with
    `C:\Users\Zq (work)\x`, with a path in brackets, and with `'C:\Zq's films\x'`.
  - `a_sentence_loses_a_date_and_a_short_title`: `waiting since 2026-12-27 18:02` and a private `Zqup`.
  - `a_sentence_keeps_its_own_words`: `The share can't be reached (os error 53)` is unchanged.
  - `packets_are_three_numbers_a_line_and_read_back`: the events that `verify::subtitle_events_of` finds are the same
    after `packets` and `packets_back`; a packet with a text in one of the three, and any fourth field, is not written.
  - `a_private_name_is_cut_only_as_a_whole_word`: `max` is cut from `for max on` and not from `maximum`.
  - `a_streamhash_line_of_another_shape_is_dropped`, `a_version_line_keeps_no_build_text`,
    `an_unknown_status_line_is_dropped`, `a_bdmt_file_keeps_only_its_name`, `the_last_lines_are_at_most_twenty`.
- [ ] **Step 2:** Run `CARGO test -p lazymkv-core report::lines`. Expected: FAIL.
- [ ] **Step 3:** Implement. Parse with `core::robot`'s own field splitter, so quotes and commas are read as the rules
  read them. When `every_reader_…` names a code that a rule reads and the table lacks, add the row with its shape.
- [ ] **Step 4:** Run it again. Expected: PASS. Commit: `report: MakeMKV's output and the other texts, cleaned`.

### Task 3: The JSON files, value by value (opus)

**Files:**
- Create: `crates/core/src/report/values.rs`

**Interfaces:**
- Consumes: `lines::sentence`, `Cuts`.
- Produces:
  - `pub enum Pass { Number, Word, Segments, Rule, Disc, Sentence, Time, Typed, OtherDisc, Blank, Out }`
  - `pub struct Table { pub file: &'static str, pub rows: &'static [(&'static str, Pass)] }`, and `pub const TABLES`
  - `pub struct Shared { pub began_unix: u64, pub own_disc: String, pub private: Vec<String>, .. }`, which also holds
    the numbers given so far to other discs and typed names
  - `pub fn clean(table: &Table, value: &Value, shared: &mut Shared, cuts: &mut Cuts) -> Value`
  - `pub fn without_ruling(table: &Table, value: &Value) -> Vec<String>` (for Task 6)

A row's first half is a path such as `/plan/titles/*/key`; `*` is one step, `**` is any number of steps and stands only
at the end. The most exact row wins. `null`, `true` and `false` pass wherever their parent passes; an empty list or
object passes. `Out` may name an object. In the files of tools and of TheDiscDB only the fields that lazymkv's reader
reads have a row, so a writing date or a program's name in a tag stays out.

| Pass | What it does |
|---|---|
| `Number` | a number passes; a text there is taken out |
| `Word` | a word of lazymkv or a tool: 1 to 64 of letters, digits, space and `_.,:+()/-`; anything else is taken out |
| `Segments` | a segment map or a list of numbers, of any length: digits and `,.:-+()` |
| `Rule` | a sentence that lazymkv builds only from its own words and numbers, up to 500 characters; the row's comment names the line that writes it |
| `Disc` | a name from the disc or TheDiscDB: up to 200 characters, control characters taken out |
| `Sentence` | `lines::sentence` |
| `Time` | seconds or milliseconds since `began_unix`; never below 0 |
| `Typed` | PR-R10 |
| `OtherDisc` | PR-R11; the job's own fingerprint passes |
| `Blank` | the key stays with an empty text or an empty list, for a text or list that lazymkv's reader must find; never a number |
| `Out` | the key is taken out |

`KNOWN_CUTS`: `Theatrical`, `Theatrical Cut`, `Director's Cut`, `Extended`, `Extended Cut`, `Extended Edition`,
`Unrated`, `Final Cut`, `Special Edition`, `Ultimate Cut`, `Ultimate Edition`, `Remastered`, `IMAX`, `Black & White`;
compared without case.

The rows that need thought (the rest are `Number` or `Word` by their type):

| File | Rows |
|---|---|
| `state.json` | `/id`, `/fingerprint`, `/disc_id`: `Word`. `/drive`: `Blank`. `/message`, `/notes/*/detail`, `/titles/*/read_errors/*/message`: `Sentence`. `/collisions`: `Blank`. Each `*_unix` and `*_ms`: `Time`. `/titles/*/filed/path`, `/titles/*/in_library/path`: `Blank`. `/titles/*/decision/…`: the rows of a decision, below |
| the plan, `/plan/…` in it | `/identity/title`, `/identity/year`, `/identity/original_language`, `/wanted/original_two_letter`, `/wanted/original`: TMDb's, `Out` where the reader takes a missing key, else `Blank`; `/wanted/original_is_english` is always written as `false`. `/identity/evidence`: `Blank`. `/evidence/sentences`: only PR-R6's mark. `/evidence/name/**`, `/evidence/labels/**`, `/evidence/rivals/*`: `Disc`. `/evidence/groups/*/key`, `/evidence/groups/*/segment_map`: `Segments`. `/titles/*/role/name`: `Out`; `/titles/*/role/edition`: `Typed`. `/notes/*/detail`: `Sentence`. `/session/discs/*`, `/session/assigned/*/fingerprint`: `OtherDisc`. `/session/episode_count`: `Out` (TMDb's; the replay fills it again) |
| a decision (`FileDecision`) | `/path`: `Out`, the whole object. `/edition`: `Typed`. `/unlisted/listed`: `Out` (TMDb's). `/notes/*/detail`, `/read_errors/*/message`: `Sentence` |
| `transitions.jsonl` | `/time_unix`: `Time`. `/event/overrides/…`: as `/overrides` of `review.json`. `/old/**`, `/new/**`, `/actions/**`: `Word` |
| `review.json` | `/overrides/titles/*/edition`: `Typed`. `/overrides/collision/*/path`: `Blank` |
| `remembered.json` | `/titles/*/segment_map`: `Segments`. `/titles/*/role/edition`: `Typed` |
| `sessions.json` | the rows of the plan's session, for each session |
| `settings.json` | `staging_root`, `movies_root`, `tv_root`, `tuning_root`: when set, `/report/staging`, `/report/movies`, `/report/shows`, `/report/tuning`. `tool_paths`, `menu_agent_command`, `menu_agent_env`: `Out` |
| `<t>/decide.json` | `/plan`, `/menu`: `Out`. `/reconcile/rip_log`: `Blank`. `/audio/*/folder`: its last part. `/audio/*/veto_line`, `/audio/*/veto/why`, and the subtitle part's `why`: `Rule`. `/subtitles/orig_lang`: `Out` or `Blank` (TMDb's). The hash of the subtitle text: `Blank`. Each part's `skipped`: `Sentence`. `/decision/decision/…`: the rows of a decision. `/decision/verify/read_errors/*/message`: `Sentence` |
| `<t>/rip-summary.json` | `dest`, `started`, `files`: `Out` |
| `<t>/mkvmerge.json` | `/tracks/*/properties/track_name`: `Disc`. `/file_name`: `Out` |
| `<t>/ffprobe-streams.json` | `/format`: `Out`. `/streams/*/tags/title`: `Disc`; `/streams/*/tags/language`: `Word` |
| `thediscdb-*.json` | the fields of `DiscDbRecord` and the types below it; names and comments as `Disc`, segment maps as `Segments` |

- [ ] **Step 1: Failing tests** in `values.rs`:
  - One test for each `Pass`, with a value that passes and one that does not.
  - `a_value_with_no_row_is_taken_out_and_counted`, `an_object_key_with_no_row_is_not_written`.
  - `every_cleaned_file_still_reads_as_its_type`: `JobRecord`, `Plan`, `Settings` (with roots that `is_absolute_root`
    takes), `Overrides`, `Remembered`, `Meta`, `Summary`, `MkvmergeIdent`, `FfprobeStreams` and `OcrSummary`, each with
    the longest values it can hold: a segment map of 600 characters, a veto line of 120.
  - `a_cleaned_thediscdb_answer_reads_as_the_same_record` (the saved answers of `corpus/thediscdb-api`).
  - `no_value_of_tmdb_passes`: one value for each TMDb row above.
  - `a_missing_episode_count_does_not_close_a_session`: `null` or no key, never 0.
  - `another_disc_of_the_session_has_the_same_number_in_every_file`: `state.json` and `sessions.json`.
  - `a_typed_name_is_a_number_and_a_known_cut_is_itself`: `Zq's own cut` gives `Typed name 1` twice; `director's cut`
    passes.
  - `times_count_from_the_start_of_the_job`, `a_cut_last_line_of_the_transitions_is_dropped`.
  - `a_settings_file_keeps_no_folder_no_tool_path_and_no_agent_command`.
  - `the_decision_keeps_its_choices_and_loses_its_path_with_the_title_and_the_text_hash`.
  - `a_tools_tags_other_than_title_and_language_stay_out`: a made-up `creation_time` and `encoder`.
- [ ] **Step 2:** Run `CARGO test -p lazymkv-core report::values`. Expected: FAIL.
- [ ] **Step 3:** Implement `clean` once for all files, and write the tables from the serde types named in "Interfaces"
  of each reader: `JobRecord`, `Plan`, `Settings`, `Overrides`, `Remembered`, `Meta`, `Summary`, `MkvmergeIdent`,
  `FfprobeStreams`, `DiscDbRecord`, and `DecideDoc` in `crates/dev/src/cmd/decide.rs` (`core` cannot see that type;
  Task 6 tests that a cleaned `decide.json` still reads as its parts).
- [ ] **Step 4:** Run it again. Expected: PASS. Commit: `report: every value of the JSON files has a ruling`.

### Task 4: The private values, the last look, and the full form (opus)

**Files:**
- Create: `crates/core/src/report/look.rs`
- Modify: `crates/core/src/report/mod.rs`

**Interfaces:**
- Consumes: Tasks 1 to 3.
- Produces:
  - `pub struct JobFiles { pub files: Vec<(String, Vec<u8>)>, pub unreadable: Vec<String> }` (relative names with `/`)
  - `pub struct ThisPc { pub user_names: Vec<String>, pub computer_names: Vec<String>, pub folders: Vec<String> }`
  - `pub enum Ruling { In(Cleaner), Out(&'static str) }` (`Out` holds the reason in words),
    `pub const RULINGS: &[(&str, Ruling)]`, `pub fn ruling(name: &str) -> Option<&'static Ruling>`
  - `pub struct Made { pub report: Report, pub disc_name: Option<String>, pub cuts: Cuts, pub left_out: Vec<String> }`
  - `pub fn full_report(files: &JobFiles, pc: &ThisPc, version: &str) -> Result<Made, String>`
  - `pub fn private_values(files: &JobFiles, pc: &ThisPc) -> Private`
  - `pub fn look(text: &str, private: &Private) -> Option<Found>`, `pub enum Found { UserName, ComputerName, Folder,
    Path, Key, Address, TmdbText }`

`private_values` gathers: the names and folders of `ThisPc`; the four roots, the tool paths and the agent's command of
`settings.json`, each whole; every `X` of `\Users\X`, `/Users/X` and `/home/X` found in any file of the job, those that
stay out included; and TMDb's titles, original titles and episode names, from the job's `tmdb*.json` and from the plan's
own copies in `state.json`, as TMDb writes them and as `naming::sanitise` does. `sentence` gets all of them. `look`
gets those with 8 characters or more that are not one of the disc's own names or TheDiscDB's.

`look` works on the text and on a copy with `\\` read as `\`. It first blanks the disc's own names (PR-R4) and the
made-up `/report/…` folders, and the addresses of `makemkv.com`, which stand in MakeMKV's own licence messages. Then it
searches:

- names: as whole words, ignoring case, where `_` counts as a letter. A name of one or two characters, and a name in
  `OWN_WORDS` (the plain words that lazymkv and MakeMKV write themselves, such as `owner`, `video`, `english`), is
  searched only as part of a path; `sentence` has already cut it from free text;
- paths: a drive letter with `:\` or `:/`, `\\x`, `//x`, `file:`, and `/Users/`, `/home/`, `/Volumes/`, `/mnt/`,
  `/private/`, `/tmp/`, `/var/`; a path on the disc is not one;
- keys: MakeMKV's (`T-` or `M-` and 40 or more of letters, digits, `_`, `@`) and a token of the shape
  `eyJ….….…`, 40 characters or more;
- addresses: `http://`, `https://`, an e-mail address, an IPv4 address of four numbers;
- TMDb's texts, as gathered.

`full_report` makes the sections in the table's order (the engine's files as `engine/state.json` and so on, PR-R13),
looks at each, and leaves out one with a hit, with the line `scan.txt was left out: after cleaning it still held the
name of a Windows user.` It then looks at the whole file, the introduction included; a hit there is a fault in
lazymkv and gives an error, not a file. The introduction says which of the parts it would expect for the job's state
are missing.

- [ ] **Step 1: Failing tests** in `look.rs` and `mod.rs`:
  - `each_kind_of_private_value_is_found`: one row for each `Found`, and one for each spelling of Review Focus 2.
  - `a_user_called_john_can_report_john_wick`, `a_user_called_owner_and_a_share_called_video_cost_no_section`,
    `a_two_letter_name_and_an_own_word_are_found_in_a_path`, `makemkvs_own_address_is_no_hit`.
  - `a_user_name_found_only_in_a_file_that_stays_out_is_still_searched`.
  - `an_episode_name_from_tmdb_is_found_and_the_same_name_on_the_disc_is_not`.
  - `a_section_with_a_hit_is_left_out_and_named`, `a_hit_in_the_introduction_is_an_error`.
  - `every_name_of_the_plans_table_has_its_ruling`: the names of the table above, one real spelling each, against
    `ruling`; and `an_unknown_name_stays_out_and_is_not_printed`.
  - `a_job_that_failed_at_the_first_step_gives_a_report`: three files in; sections for the three; the introduction says
    that there is no scan, no plan and no rip.
  - `a_file_that_is_not_utf8_or_not_json_is_left_out_and_named`.
- [ ] **Step 2:** Run `CARGO test -p lazymkv-core report`. Expected: FAIL on the new tests.
- [ ] **Step 3:** Implement. **Step 4:** Run it again. Expected: PASS. Commit: `report: the full form, with a second
  look that knows nothing of the first`.

### Task 5: The small form (sonnet)

**Files:**
- Create: `crates/core/src/report/small.rs`

**Interfaces:**
- Consumes: `JobFiles`, `ThisPc`, `look`, `Report`.
- Produces: `pub fn small_report(files: &JobFiles, pc: &ThisPc, version: &str) -> Result<Made, String>` (`disc_name` is
  None)

One section, `small.json`, with exactly these keys (PR-R12; "count" is `0`, `1`, `2 to 9` or `10 or more`):

| Key | Value |
|---|---|
| `lazymkv`, `makemkv`, `mkvmerge`, `ffprobe`, `ffmpeg` | versions |
| `disc` | `bluray`, `dvd` or `unknown`; whether it is UHD |
| `state`, `failure`, `failed_from` | the engine's words |
| `path` | the states and events in order, words only; one that comes again is not written again |
| `kind`, `kind_source`, `mode`, `identity_step` | the plan's words |
| `identity_sure`, `title_sure` | yes or no: whether each reached the job's `auto_threshold` |
| `reviews`, `notes` | the reasons' and notes' words, without their detail |
| `titles_in_scan`, `titles_planned`, `titles_ripped`, `titles_filed`, `read_errors` | counts |
| `makemkv_messages` | each message number with its count |
| `failed_calls` | the tool's name and its exit code |
| `settings_changed` | the names of the settings that are not at their default, without values |
| `agent_mode` | on or off |

- [ ] **Step 1: Failing tests:** `the_small_form_of_a_filed_job_and_of_an_early_failure` (two whole expected
  documents); `every_text_in_the_small_form_is_from_a_fixed_list` (collects every text of the documents above and of a
  job with every review reason, and checks each against the serde words of the enums, the settings' keys, the tools'
  names and the version shape); `the_small_form_of_two_discs_with_the_same_course_is_the_same` (two jobs with other
  labels, lengths, sizes, fingerprints and numbers give equal files); `a_job_without_a_state_says_so`.
- [ ] **Step 2:** Run `CARGO test -p lazymkv-core report::small`. Expected: FAIL.
- [ ] **Step 3:** Implement from typed values only: no text of a file is copied unless it was read into an enum or a
  version. **Step 4:** Run it again. Expected: PASS. Commit: `report: the small form names no disc`.

### Task 6: Whole stand-in jobs, with secrets planted (opus)

**Files:**
- Create: `crates/fake-tools/tests/report.rs`

**Interfaces:**
- Consumes: `full_report`, `small_report`, `without_ruling`, `ruling`; `Harness` of the engine's test kit.

The jobs: `movie-direct` filed; `movie-direct-two-subs` with tuning evidence on; a TV disc held and answered; a whole
copy (`movie-direct-copy`); a collision; a job discarded; and failures at the fingerprint, the scan
(`movie-direct-licence`), the rip (`movie-direct-read-errors`), the remux (`movie-direct-remux-error`) and with tools
missing (`movie-direct-old-tools`). The harness's folders, user and TMDb answers get `Zq` names; the TMDb title,
original title and episode names are `Zqtmdb…` texts that are not on the disc.

- [ ] **Step 1: Write the tests:**
  - `every_file_of_every_stand_in_job_has_a_ruling`: `ruling(name)` is `Some` for each. It fails when the engine
    writes a new file.
  - `every_value_of_every_stand_in_job_has_a_ruling`: `without_ruling` is empty for each JSON file. It fails when a
    record gets a new field.
  - `nothing_planted_comes_through`: for each job, before the report, plant in **every** file: a line with a path of
    each spelling, a MakeMKV key, a token, an e-mail address, the user's and the PC's name, and the subtitle line
    `Zqline I never said that`; into text files as a new line, as a `MSG` line with the value as a parameter and at the
    end of a long line; into JSON files as below. No `Zq` is in either form.
  - `nothing_planted_in_any_json_value_comes_through`: for each JSON file and each text value in it, one at a time, the
    value is replaced by a path, then by a key, then by the user's name in a sentence; only that file is cleaned and
    looked at; it is left out or holds no `Zq`. Values with no shape (a subtitle line, a TMDb text) are planted in
    every value whose row is not `Disc`, `Word`, `Rule` or `Sentence`, and in every file that stays out.
  - `a_message_with_tmdbs_title_loses_it`: the engine's own sentences, made by the stand-in jobs of a collision, a
    replacement and an unreadable library folder, hold no `Zqtmdb`.
  - `a_cleaned_decide_json_still_reads_as_its_parts`: `Report`, `AudioEntry`, `SubtitleEntry` and `FileDecision`.
  - `no_word_of_lazymkv_or_makemkv_as_a_user_name_costs_a_section`: every plain word of 3 letters or more in the
    cleaned sections of the stand-in jobs, outside `Disc` and `Sentence` values, is tried as the user's name; the
    report has the same sections. It keeps `OWN_WORDS` complete.
  - `the_rows_that_pass_a_text_are_these`: the list of all `Disc`, `Word`, `Rule` and `Sentence` rows, written out here.
    A new one makes the test fail, so somebody must decide that no subtitle line and no TMDb text can stand there.
  - `the_last_look_alone_finds_a_path_that_the_tables_let_through`: with a table whose every row is `Disc`, the planted
    paths, keys and names still do not come through.
- [ ] **Step 2:** Run `CARGO test -p fake-tools --test report -- --test-threads=2`. Expected at first: failures that
  name files and values without a ruling. Give each one a ruling in `RULINGS` or `TABLES`, and list those rulings in
  the task's report: a value that passes as `Disc` or `Sentence` is a decision, not a chore.
- [ ] **Step 3:** Run it again. Expected: PASS. Commit: `report: no planted name, path, key, subtitle line or TMDb
  text comes through`.

### Task 7: `lazymkv-dev report open` and `report replay` (opus)

**Files:**
- Create: `crates/dev/src/cmd/report.rs`
- Modify: `crates/dev/src/cmd/mod.rs`, `crates/dev/src/lib.rs` (one row of `COMMANDS`), `crates/dev/src/cmd/decide.rs`
  (a function that builds `DecideInputs` from recorded parts)
- Test: `crates/fake-tools/tests/report.rs`

**Interfaces:**
- Consumes: `report::read`, `values::clean`, `cmd::plan`'s run, `read_decide_inputs`, `decide_doc(&DecideInputs) ->
  DecideDoc`, `clients::refetch_record`, `clients::refetch_search`, `cmd::compare_job::compare`.
- Produces: `("report", cmd::report::run as Command, "open FILE --out DIR | replay FILE [--out DIR]")`

`open` writes each section to its name under `DIR/<job ID>`; `DIR` must be new or empty. The folder has the job's ID as
its name, so a replay's `slug` is the engine's. It writes nothing outside `DIR`, turns the packet files back, and prints
what the report lacks for a replay. `replay` opens the report into a temporary folder (or `--out`), then:

1. With `TMDB_TOKEN` set and TMDb's number in the report, it fetches the record, the seasons and the searches again
   and writes `tmdb.json`, `tmdb-record.json` and `tmdb-search.json`. Without a token it prints `No TMDB_TOKEN: the
   film or show cannot be looked up, so the plan will differ where TMDb decided.` and takes TMDb's lines out of
   `lookup-status.txt`.
2. It plans with the report's settings, remembered disc, sessions and answers. `dev` cannot call the engine's
   `replay_options` (`crates/engine/src/file_phase.rs:312`), so it builds the same `PlanOptions` itself, with
   `engine/state.json` as `again` and `planned`. A session without an episode count gets it from the fetched season.
3. For each title with a `decide.json` it reads the folder with `read_decide_inputs`, puts the recorded `audio` and
   `subtitles` parts in place of the ones read, and calls `decide_doc` (PR-R9).
4. It cleans its own results with the same tables, hands both sides to `compare_job::compare`, which already knows a
   plan that was made again, and prints the differences. When the engine used a menu map, or found something in the
   library, it adds one line that says so, since neither is in a report.

Exit codes: 0 the same, 1 different, 2 the file cannot be read, is a small report, or lacks what a plan needs.

- [ ] **Step 1: Failing tests** in `crates/fake-tools/tests/report.rs`:
  - `a_filed_film_replays_the_same`: a report of `movie-direct`, replayed with the harness's TMDb answers behind the
    transport and a token: exit 0, for the plan and for the decision, the list of facts (`FactsSummary`) included. The
    same for a TV job that was answered on the sheet, for a whole copy, for a job with two subtitles with tuning
    evidence on and with it off, and for a job whose lookup came late (`movie-direct-lookup-late`).
  - `a_job_that_met_the_library_or_a_menu_map_says_so`.
  - `a_changed_rule_is_seen`: `auto_threshold` changed in the opened folder gives exit 1 and names the value.
  - `without_a_token_the_replay_says_what_it_cannot_compare`: exit 1, the sentence above, and no request sent.
  - `an_early_failure_is_opened_and_not_replayed`: exit 2 and `This report has no scan: the job failed before it.`
  - `a_small_report_cannot_be_replayed`: exit 2 and a sentence that says so.
  - `a_report_with_a_section_deleted_says_what_it_lacks`.
  - `open_writes_only_inside_its_folder`: a hand-made report with the section names of Task 1's refusals is refused,
    and a folder that is not empty is refused.
- [ ] **Step 2:** Run `CARGO test -p fake-tools --test report`. Expected: FAIL on the new tests.
- [ ] **Step 3:** Implement. **Step 4:** Run it, and `CARGO test -p lazymkv-dev`. Expected: PASS. Commit:
  `lazymkv-dev report: open a report and replay it`.

### Task 8: `lazymkvctl report JOB` (sonnet; after menu runtime step 3 is merged)

**Files:**
- Create: `crates/ctl/src/report.rs`
- Modify: `crates/ctl/src/lib.rs` (`OWN_COMMANDS`, `USAGE`, one line of `own`), `crates/core/src/record.rs` and
  `crates/engine/src/cleanup.rs` (`job_id_shaped` moves to `core`, unchanged)
- Test: `crates/ctl/src/tests.rs`

**Interfaces:**
- Consumes: `full_report`, `small_report`, `report::write`, `job_id_shaped`, `platform::win::program_data`,
  `lazymkv_platform::read_plain`.
- Produces: `report JOB [--small] [--to FILE] [--data DIR]`

- It talks to no engine and opens no connection. It reads the job's folder below `--data`, or below the default data
  folder on Windows; elsewhere `--data` is needed.
- `JOB` must have a job ID's shape, so it cannot name another folder. A link inside the folder is not followed, and a
  file above 32 MB is not read; both are named as left out.
- `ThisPc` comes from the environment (`USERNAME`, `USERDOMAIN`, `COMPUTERNAME`, the last part of `USERPROFILE`; `USER`
  and `HOME` elsewhere) and the data folder.
- The file goes to the current folder as `lazymkv-report-<first 8 of the job ID>-<number>.txt`, or
  `lazymkv-report-small.txt`; a name that is taken gets ` (2)` and so on. `--to` names another file; one that exists is
  refused. No file is ever written over.
- Exit codes: 0 written; 1 the job or the file could not be read or written; 2 an argument is wrong.
- A job that does not exist gives: `There is no job JOB here. lazymkvctl status lists the jobs, and lazymkvctl history
  the older ones. A disc that lazymkv could not read at all gets no job, and so no report.`

- [ ] **Step 1: Failing tests** in `tests.rs`:
  - `report_writes_the_file_and_says_what_is_in_it`: the four lines of "What the person sees", checked as text.
  - `the_small_report_names_no_disc_on_the_screen_or_in_its_file_name`.
  - `report_never_writes_over_a_file` (both the default name and `--to`).
  - `report_needs_no_engine`: no connector, and a transport that fails the test when it is used.
  - `a_job_that_is_not_there_and_a_word_that_is_no_job_id`: exit 1 and exit 2; `..\x` is the second.
  - `a_file_that_changes_or_disappears_while_it_is_read_is_named` and `a_link_in_the_folder_is_not_followed`.
  - `the_private_names_come_from_the_environment`: `USERNAME=Zqperson` in the context and `Zqperson` in the scan's
    messages gives a report without it.
- [ ] **Step 2:** Run `CARGO test -p lazymkv-ctl report`. Expected: FAIL.
- [ ] **Step 3:** Implement. **Step 4:** Run `CARGO test -p lazymkv-ctl` and `CARGO test -p lazymkv-engine cleanup`.
  Expected: PASS. Commit: `lazymkvctl report JOB: a file about one job, and nothing sent`.

### Task 9: The words for users, the notes and the close (controller; sonnet for the documents)

**Files:**
- Create: `docs/phase5/problem-report.md`
- Modify: `CONTRIBUTING.md`, `docs/privacy.md`, `README.md`, the spec (PU-11 "as built", section 4.5's list of
  commands, section 15)

- [ ] **Step 1:** `CONTRIBUTING.md`, the first way to help, becomes: run `lazymkvctl report JOB`, read the file, open an
  issue, attach it, and say what you expected. An issue is public. The full form shows which disc it is; `--small` does
  not, and we can do less with it. Do not post the output of `review --json` or `plan`: they hold your folders and lines
  of the subtitles. A disc with no job: say what the message said.
- [ ] **Step 2:** `docs/privacy.md`: the report moves from "Planned" to its own short part: the file stays on the PC
  until the person sends it; what each form holds. `README.md`: one line where the commands are listed.
- [ ] **Step 3:** The notes `docs/phase5/problem-report.md`: what was built, the rulings PR-R1 to R13 and those made on
  the way, each with its cost if it is wrong, both tables as built, the known limits, the tests.
- [ ] **Step 4: Real jobs, read only, on the owner's word.** The private recordings are not job folders, so the last
  check is on the mini PC: both forms for a few real jobs, written there, looked at there, and searched for the PC's own
  names and folders by a script that prints counts only. Ask the owner for this by name. Nothing of it is published.
- [ ] **Step 5:** The whole-branch review by a fresh reviewer (opus), who is asked one question above all: how could a
  name, a path, a key, a subtitle line or TMDb's text still come through? One fix wave.
- [ ] **Step 6: Stop.** Ask the owner for the push and a draft pull request. CI runs everything on three systems. The
  owner reads one real report of each form before it is marked ready.

## Known limits, to be told

- A home-made disc's label, and any text MakeMKV reads from the disc, is shown in the full form (PR-R3).
- A name that is on this PC but in none of the places that are searched, such as a friend's name typed as a cut's name,
  is kept out only by the tables.
- A report cannot show why a tool failed when the reason stands only in the tool's own error output, which stays out.
  The exit code and, for mkvmerge, the last lines are there.
- A disc that never got a fingerprint has no job, so it has no report.
- The replay cannot check the measuring of sound or the reading of subtitles, and it does not know what the library held
  or what the menu map said (PR-R9). Such a job can differ in its name, its copy number or a dropped commentary.
- A sentence loses everything after a path but its error number, so a reason in words can be missing.

## Not in this plan

- A button in the desktop app. The app can call the same two functions of `core::report`.
- Sending a report from lazymkv. It never does.
- A report without a job (the engine's own log, the self-test).
- A report about several jobs, or about a season.
