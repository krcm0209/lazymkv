# Agent Mode Step 3: The Job Keeps the Menu's Files — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** When agent mode is switched on, a job copies the files a Blu-ray Java menu needs into its own folder while
the disc is in the drive, under a size cap, and a job with the mode off behaves exactly as today.

**Architecture:** One pure rule in `lazymkv-core` says which files are menu files and whether a listing may be kept.
One function in `lazymkv-tools` copies them into `<job>\menu-files.lazymkv-new\` and renames that folder to
`<job>\menu-files\` only when every file is whole. The engine calls it inside the Fingerprint work, after the disc's
recording is written and before `FingerprintDone` is fed, on both paths the state `Detected` has. A failure of the
copy never fails the job.

**Tech Stack:** Rust (the workspace's pinned toolchain), no new crate. Python 3 and the spike's tools only for the
private proof on the Mac.

**Spec:** `docs/superpowers/specs/2026-12-04-menu-agent-mode-design.md`, part 12 "Step 3", with AD-2 and AD-17. It
carries over part 10 of `docs/superpowers/specs/2026-11-24-menu-crawler-design.md` (CM-8).

## Three questions for the owner

The plan goes ahead on the recommended answer of each; an answer in review changes it.

1. **Which setting switches the keeping on?** Recommended: the mode's own key, added now as `menu_agent_command` (a
   list: the program and its arguments; empty means off). AD-2 says the mode has no second switch. Until step 5 ships,
   a set command only makes a job keep the files; nothing starts the command. Cost: the key's name and type are fixed
   before step 5 is planned. The other answer, an on/off key of its own, costs more: it is a second switch against
   AD-2, and it can never be removed, because every job keeps a copy of its settings and an unknown key is refused.
2. **Where does cargo run?** `main` pins toolchain 1.100.1 and three newer crates since 2026-12-06; the Mac has
   1.100.0 and the older crates. Recommended: the Mac, after one download (`rustup toolchain install 1.100.1
   --no-self-update`, then one `cargo fetch --locked`). Cost: about 200 MB of downloads. The other answer is the mini
   PC, which is shared with the engine and other sessions' builds.
3. **One real disc before the pull request?** Recommended: yes. Everything else is tested on made-up folders; only a
   disc in the mini PC's drive shows how many seconds the copy adds while the job holds the drive. Cost: you put one
   Blu-ray with a Java menu in the drive once, and the branch is built on the mini PC. Without it the number is first
   seen in step 5's acceptance.

## What was measured while planning

- **The 13 mapped discs** need 43 to 309 menu files and 4.3 to 13.0 MiB each (296 `JAR`, 120 `BDJO`, 1,456
  `CLIPINF`, 11 `AUXDATA`, 102 `CERTIFICATE` files in all). The deepest path has 5 parts, the longest 65 characters,
  and no name leaves ASCII. The crawler design measured 0.5 to 130 MB over the 31 captured Java discs, one disc with
  2.1 GB of padding in its Java folder; phase 3's whole-disc copy met a disc that lists two Java files of about 1 GB.
- **The kept set is enough to run the menu (the proof).** For each of the 13 discs a tree was built from only what
  a job would hold (the files `is_nav_file` keeps today, the five folders, and empty stand-ins of the clips' sizes
  from the listing) and the Mac's map was replayed on it in the spike's sandbox, one run an entry. What the trees
  leave out of the Mac's working copies: `BDMV\BACKUP` (2,666 files) and the `BDMV\META` files that are not `DL\*.xml`.
  Result: see "The proof's result" at the end of this plan.
- **The code** (map in the plan's working folder, `code-map.md`): a new job's recording is not a step. It runs on its
  own thread (`arrival.rs`, `spawn_recording`) with no settings, no log, no note and no cancel. A restart, a return
  and a Retry record through another function (`steps.rs`, `snapshot_aside`), whose swap knows three entries and
  fails on a fourth. Every error of `tools::snapshot` fails the job. `files.json` already lists every file of the disc
  with its size. The tuning share's mirror copies the whole job folder. Nothing ever deletes a job folder.

## Global Constraints

- The repository is public: no disc title, person's name, host, share or user name in any committed file, commit
  message or pull request text. A disc is `disc-NN` or nothing. The owner's data under `~/lazymkv-menu-spike/` is only
  read; writing is allowed only under `~/lazymkv-menu-spike/out/`. Nothing of it is copied into the repository.
- Commits are signed with the owner's key through the global git config, as `krcm0209
  <17315774+krcm0209@users.noreply.github.com>`; never `--no-gpg-sign` or `--no-verify`; no agent attribution in a
  commit or in pull request text. `git log -1 --format='%G? %an <%ae> %cn <%ce>%n%B'` must show `G`.
- Nothing is pushed and no pull request is opened without the owner's word. Nothing is built, written or changed on
  the mini PC without the owner's yes; no download without the owner's yes.
- No new crate. `Cargo.lock` does not change.
- **Mode off is today.** With `menu_agent_command` empty (the default), a job folder, `job.log`, the job's notes and
  `lazymkv-capture disc`'s output are what they are on `main`. The only differences allowed are the new key in every
  serialised settings block and the files this plan names.
- `tools::snapshot`, `SNAPSHOT_ENTRIES`, the reducer in `core/src/job.rs` and `crates/capture` do not change.
- Never copied: anything under `AACS` or `BDMV\STREAM`.
- The caps are constants: 512 MiB, 4,096 files, 120 seconds.
- A failure of the copy never fails, holds or fails over the job: the partial folder is removed, one line goes to
  `job.log`, one note is put on the job, and the job goes on as today.
- `<job>\menu-files\` exists only whole: it is made by one rename of a folder whose every file was copied, compared
  with the listed size and flushed.
- Cargo on the Mac is always run with `RUSTUP_AUTO_INSTALL=0`, `PATH="$HOME/.cargo/bin:$PATH"` and
  `LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models"`, `--locked --offline`. The workspace run is
  `env CI=1 cargo test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- --skip real_mkvmerge`;
  when other sessions load the Mac, the engine's stand-in tests are run again with `-- --test-threads=2`.
- A disc's Java runs only inside the spike's existing macOS sandbox. This step starts no disc code anywhere else.

## Early stops

Each is written to the ledger and sent to the owner with its facts; nothing after it runs without an answer.

- **K1.** The proof shows an entry that differs or has no effect on the kept set (the kept set is not enough).
- **K2.** Cargo cannot run where the owner allowed it.
- **K3.** The work needs a new crate, a change to `tools::snapshot`, to `SNAPSHOT_ENTRIES`, to the reducer, or to
  `crates/capture`'s pinned output.
- **K4.** A pinned file changes by more than this plan's one line (the eight characterisation files, the settings'
  serialisation test), or a test that exists today has to be changed for another reason than the new key or note.
- **K5.** The mini PC is needed for anything the owner's yes does not name.

One stop always happens: after the whole-branch review (Task 9), before any push.

## The planner's rulings

Each with what it costs if wrong. None is ruled on by the owner yet.

- **KF-1 (the switch).** Question 1's recommended answer. Cost: as said there.
- **KF-2 (the place).** `<job>\menu-files\`, holding the disc's own relative paths (`menu-files\BDMV\JAR\…`,
  `menu-files\CERTIFICATE\…`). Cost: step 4 puts `nav\`, this folder and the stand-ins together into one tree (CM-8).
- **KF-3 (which files).** Everything under `BDMV/JAR/`, `BDMV/BDJO/`, `BDMV/CLIPINF/`, `BDMV/AUXDATA/` and
  `CERTIFICATE/`, at any depth, compared without regard to case. `BDMV/BACKUP` is not kept. Cost: a disc whose menu
  reads a backup copy or a file elsewhere gets no working menu; the proof covers 13 discs.
- **KF-4 (a Java menu).** A disc has one when its listing holds a `BDMV/BDJO/*.bdjo` file. Nothing reads
  `index.bdmv`. Cost: a disc with such a file and a menu that never uses it keeps a few megabytes nobody reads.
- **KF-5 (the caps are constants).** 512 MiB and 4,096 files, checked on the listing before a byte is copied; 120
  seconds for the copy. 512 MiB is four times the largest real need measured and a quarter of the padded disc. Cost: a
  real menu over a cap gets no map until the constant is raised; a setting would be one more pinned key.
- **KF-6 (no space check).** The data folder's free space is not read. A copy that runs out of space ends as any
  failed copy. Cost: with under 512 MiB free the copy can take the volume to nothing for a moment before it fails.
- **KF-7 (the files stay).** Step 3 never deletes kept files; they stay in the job folder as everything there does.
  Cost: with the mode on, about 8 MiB a disc collects on the data volume (the 13 average 7.6), at most 512 MiB a
  disc. When they may go is step 5's to say (proposal: once the job's map is written).
- **KF-8 (the mirror leaves them out).** The tuning share's copy of the job folder skips `menu-files`. Cost: that
  copy is no longer the whole job folder; a job folder restored from it has no menu files.
- **KF-9 (kept is kept).** A job folder that has `menu-files\` is not copied to again; a leftover
  `menu-files.lazymkv-new\` is removed first. The Fingerprint step compares the fingerprint before, so the folder is
  this disc's as far as lazymkv can tell. Cost: none known; the folder is whole by how it is made.
- **KF-10 (inside Fingerprint).** No new state, action or event; the copy runs after the recording and before
  `FingerprintDone`, on both paths. Cost: the job holds the drive's token for the copy's seconds, and two call sites
  must stay alike.
- **KF-11 (the listing is the job's).** The copy plans from `<job>\files.json`, not from a new walk of the disc. A
  file whose copied bytes differ from the listed size fails the copy. Cost: none known.
- **KF-12 (names).** A menu file path is refused when a part of it is empty, `.` or `..`, holds one of
  `\ : * ? " < > |` or a control character, ends in a space or a dot, or when the whole path is over 150 bytes (the
  13 discs' longest is 65; with 150 a kept file's full path stays under Windows' 260 in the default data folder). One
  refused path means nothing is kept. Cost: a disc with such a name in a menu folder gets no map.
- **KF-13 (one note).** `menu_files_not_kept`, with the sentence as its detail, for "over the cap" and "could not be
  kept". No note when files were kept, when the disc has no Java menu, or when the copy was stopped by a cancel or a
  removed disc. A later pass that keeps the files takes the note away. Cost: a user with the mode on and a disc
  without a Java menu sees the reason only in `job.log`.
- **KF-14 (cancel).** The new job's recording thread gets the worker's cancel token, and only the menu copy reads
  it. Cost: a cancel during the recording itself still waits for it, as today.
- **KF-15 (a developer command).** `lazymkv-dev menu keep ROOT --out DIR` runs the same function on any folder or
  drive. Cost: one more verb; it is what the kept-set check and the real disc use.
- **KF-16 (the design comes along).** The branch is `main` with the design document's commit merged in, so the pull
  request that builds step 3 also brings the approved design to `main`. Cost: the design becomes public with this
  pull request; the step 1 and step 2 plans and results stay on their local branches.
- **KF-17 (the notes file).** `docs/menu-agent/step-3-keep-menu-files.md`, in the form phase 3's notes have. Cost: a
  new docs folder.

## Review Focus

Five conditions the spec implies and that are most likely to bite a user. Each has its test in the task named.

1. **A Java folder padded past the cap** (a sparse 600 MiB file): nothing is copied, the note says so, the job
   reaches `Fingerprinted`. Tasks 1, 5.
2. **A menu file that cannot be read, or whose size is not the listed one:** the partial folder is gone, the note
   says so, the job reaches `Fingerprinted`. Tasks 2, 5.
3. **A restart, a return or a Retry in `Detected`** with `menu-files\` there, and with a leftover
   `menu-files.lazymkv-new\`: the recording's swap still works, the kept folder is untouched, the leftover is gone.
   Task 5.
4. **A cancel or a removed disc during the copy:** the copy stops within one chunk and leaves no folder. Tasks 2, 5.
5. **Mode off on a disc that has every menu folder:** no `menu-files`, no log line, no note; and `lazymkv-capture
   disc` is byte for byte what it is today. Task 5 (the capture test is not touched).

## Models

| Task | Implementer | Reviewer |
|---|---|---|
| 1 the rule | sonnet | sonnet |
| 2 the copy | sonnet | opus |
| 3 the setting | sonnet | sonnet |
| 4 the note | sonnet | sonnet |
| 5 the engine | opus | opus |
| 6 the mirror | sonnet | sonnet |
| 7 the developer command and the documents | sonnet | sonnet |
| 9 whole-branch review | | opus |

Tasks 0, 8, 9 and 10 are the controller's. Only the controller runs anything that touches the owner's data or the
mini PC.

---

### Task 0: The ledger, cargo, the baseline (the controller)

- [ ] **Step 1:** The plan's workspace and ledger (`scripts/sdd-workspace`), with the owner's answers to the three
  questions as its first entries.
- [ ] **Step 2:** Cargo as question 2 was answered. On the Mac: the two download commands, then
  `rustup toolchain list` shows 1.100.1.
- [ ] **Step 3:** The baseline: the workspace run of Global Constraints on the branch's head. Record passed, failed,
  ignored. A failure here that `main` also has is recorded, not fixed.
- [ ] **Step 4:** Copy the proof's result from this plan into the ledger. K1 if it is not clean.

### Task 1: The rule (`lazymkv-core`)

**Files:**
- Modify: `crates/core/src/snapshot.rs`

**Interfaces:**
- Consumes: `crate::fingerprint::DiscFile { path: String, size: u64 }`.
- Produces:

```rust
pub const MENU_FILES_MAX_BYTES: u64 = 512 * 1024 * 1024;
pub const MENU_FILES_MAX_FILES: usize = 4096;
pub const MENU_FILE_PATH_MAX: usize = 150;

pub fn is_menu_file(relative_path: &str) -> bool;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuFilesPlan {
    NoJavaMenu,
    Refused { path: String },
    OverCap { files: usize, bytes: u64 },
    Keep { files: Vec<DiscFile>, bytes: u64 },
}
pub fn menu_files_plan(files: &[DiscFile], max_bytes: u64, max_files: usize) -> MenuFilesPlan;
```

- [ ] **Step 1: Write the failing tests** in the file's test module:

```rust
#[test]
fn menu_files_are_the_five_folders_at_any_depth_and_in_any_case() {
    for path in ["BDMV/JAR/00000.jar", "BDMV/JAR/00000/img/a.png", "bdmv/bdjo/00000.bdjo", "BDMV/CLIPINF/00001.clpi",
                 "BDMV/AUXDATA/sound.bdmv", "CERTIFICATE/app.discroot.crt", "CERTIFICATE/BACKUP/id.bdmv"] {
        assert!(is_menu_file(path), "{path}");
    }
    for path in ["BDMV/STREAM/00001.m2ts", "AACS/Unit_Key_RO.inf", "BDMV/BACKUP/BDJO/00000.bdjo", "BDMV/index.bdmv",
                 "BDMV/PLAYLIST/00001.mpls", "BDMV/META/DL/bdmt_eng.xml", "BDMV/JAR", "CERTIFICATE", "BDMV/JARS/a",
                 "VIDEO_TS/VTS_01_0.IFO", "X/BDMV/JAR/a.jar"] {
        assert!(!is_menu_file(path), "{path}");
    }
}

#[test]
fn a_disc_without_a_bdjo_file_has_no_java_menu() {
    let files = [file("BDMV/CLIPINF/00001.clpi", 10), file("BDMV/JAR/00000.jar", 10), file("BDMV/BACKUP/BDJO/0.bdjo", 1)];
    assert_eq!(menu_files_plan(&files, 100, 10), MenuFilesPlan::NoJavaMenu);
}

#[test]
fn the_plan_keeps_the_menu_files_in_listing_order_and_nothing_else() {
    let files = [file("AACS/Unit_Key_RO.inf", 1), file("BDMV/BDJO/00000.bdjo", 2), file("BDMV/CLIPINF/00001.clpi", 3),
                 file("BDMV/STREAM/00001.m2ts", 1 << 40), file("BDMV/index.bdmv", 4), file("CERTIFICATE/id.bdmv", 5)];
    assert_eq!(
        menu_files_plan(&files, 10, 3),
        MenuFilesPlan::Keep { files: vec![files[1].clone(), files[2].clone(), files[5].clone()], bytes: 10 }
    );
}

#[test]
fn one_byte_or_one_file_over_a_cap_keeps_nothing() {
    let files = [file("BDMV/BDJO/00000.bdjo", 6), file("BDMV/JAR/00000.jar", 5)];
    assert_eq!(menu_files_plan(&files, 10, 9), MenuFilesPlan::OverCap { files: 2, bytes: 11 });
    assert_eq!(menu_files_plan(&files, 11, 1), MenuFilesPlan::OverCap { files: 2, bytes: 11 });
    assert!(matches!(menu_files_plan(&files, 11, 2), MenuFilesPlan::Keep { .. }));
    let huge = [file("BDMV/BDJO/00000.bdjo", u64::MAX), file("BDMV/JAR/00000.jar", u64::MAX)];
    assert_eq!(menu_files_plan(&huge, 10, 9), MenuFilesPlan::OverCap { files: 2, bytes: u64::MAX });
}

#[test]
fn a_name_the_copy_does_not_take_refuses_the_whole_plan() {
    let long = format!("BDMV/JAR/{}.jar", "a".repeat(200));
    for bad in ["BDMV/JAR/../x.jar", "BDMV/JAR//x.jar", "BDMV/JAR/a:b.jar", "BDMV/JAR/a\\b.jar", "BDMV/JAR/a.jar.",
                "BDMV/JAR/a.jar ", "BDMV/JAR/a\u{1}.jar", "BDMV/JAR/a?.jar", long.as_str()] {
        let files = [file("BDMV/BDJO/00000.bdjo", 1), file(bad, 1)];
        assert_eq!(menu_files_plan(&files, 100, 10), MenuFilesPlan::Refused { path: bad.to_string() }, "{bad}");
    }
}
```

- [ ] **Step 2:** Run `cargo test -p lazymkv-core --locked --offline snapshot`. Expected: the five fail to compile.
- [ ] **Step 3: Implement.** `is_menu_file`: the ASCII-uppercased path starts with one of `BDMV/JAR/`, `BDMV/BDJO/`,
  `BDMV/CLIPINF/`, `BDMV/AUXDATA/`, `CERTIFICATE/`. A Java menu: some path that upper-cased starts with `BDMV/BDJO/`
  and ends with `.BDJO`. `menu_files_plan` answers in this order: `NoJavaMenu`; `Refused` with the first menu file in
  listing order that breaks KF-12; `OverCap` when the count is over `max_files` or the sum (saturating) is over
  `max_bytes`; else `Keep`. A doc comment on each item names this plan's ruling.
- [ ] **Step 4:** Run the same command. Expected: PASS, and `navigation_files_are_recognised` still passes.
- [ ] **Step 5:** Commit `core: which files a Java menu needs, and whether a listing may be kept`.

### Task 2: The copy (`lazymkv-tools`)

**Files:**
- Create: `crates/tools/src/menu_files.rs`
- Modify: `crates/tools/src/lib.rs` (the module and `pub use menu_files::{keep_menu_files, MenuFilesKept, Stop,
  MENU_FILES_DIR, MENU_FILES_NEW};`)

**Interfaces:**
- Consumes: Task 1's `menu_files_plan`, `MenuFilesPlan`; `DiscFile`.
- Produces:

```rust
pub const MENU_FILES_DIR: &str = "menu-files";
pub const MENU_FILES_NEW: &str = "menu-files.lazymkv-new";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop { Cancelled, OutOfTime }

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuFilesKept {
    AlreadyKept,
    NoJavaMenu,
    Kept { files: usize, bytes: u64 },
    OverCap { files: usize, bytes: u64 },
    Failed { reason: String },
    Stopped(Stop),
}

/// Never panics on an I/O error and never returns one: every failure is `Failed` with the temporary folder removed.
pub fn keep_menu_files(
    root: &Path,
    files: &[DiscFile],
    job_dir: &Path,
    max_bytes: u64,
    max_files: usize,
    should_stop: &dyn Fn() -> Option<Stop>,
) -> MenuFilesKept;
```

What it does, in order:
1. `<job_dir>/menu-files` is a folder: `AlreadyKept`. It is something else: `Failed { reason: "menu-files is not a
   folder" }`.
2. A `<job_dir>/menu-files.lazymkv-new` of any kind is removed. A failure is `Failed`.
3. `menu_files_plan`: `NoJavaMenu` and `OverCap` are returned as they are; `Refused { path }` is
   `Failed { reason: "a file name the job does not copy: <path>" }`.
4. Each planned file, in order: `should_stop()` is asked before the file and after every chunk of 1 MiB; the
   destination's folders are made; the destination is made with `create_new`; the bytes are copied; the count must
   equal `file.size`, else `Failed { reason: "<path> is <n> bytes, the disc listed <m>" }`; the file is flushed with
   `sync_all`. An I/O error is `Failed { reason: "<path>: <error>" }`. Files are made new, so no attribute of the
   disc's file is carried over.
5. The temporary folder is renamed to `menu-files`: `Kept { files, bytes }`.
6. On `Failed` and on `Stopped` the temporary folder is removed (its own error ignored) before returning.

- [ ] **Step 1: Write the failing tests** (helpers `write`, `crate::testutil::temp_dir` as `snapshot.rs` has them; a
  made-up disc with `BDMV/BDJO/00000.bdjo`, `BDMV/JAR/00000.jar`, `BDMV/JAR/00000/a.png`, `BDMV/CLIPINF/00001.clpi`,
  `CERTIFICATE/id.bdmv`, `BDMV/STREAM/00001.m2ts`, `AACS/Unit_Key_RO.inf`, `BDMV/index.bdmv`; `listing(root)` is
  `list_files(root).unwrap()`; `never` is `&|| None`):

```rust
#[test]
fn the_menu_files_are_kept_whole_at_their_paths_and_nothing_else_is() {
    // Kept { files: 5, bytes: <sum> }; every kept file's bytes equal the disc's; the folder holds exactly those five
    // paths; no STREAM, AACS or index file; no menu-files.lazymkv-new is left.
}
#[test]
fn a_disc_without_a_java_menu_leaves_the_job_folder_untouched() { /* NoJavaMenu; job_dir has no new entry */ }
#[test]
fn over_the_cap_nothing_is_copied() {
    // the jar made 600 MiB long with File::set_len (no bytes written); the real caps: OverCap { files: 5, bytes: .. };
    // job_dir has neither folder
}
#[test]
fn a_folder_already_kept_is_left_as_it_is() {
    // job_dir/menu-files/marker exists before: AlreadyKept; marker still there; nothing else in it
}
#[test]
fn a_leftover_temporary_folder_is_removed_first() { /* job_dir/menu-files.lazymkv-new/stale: Kept; stale is gone */ }
#[test]
fn a_file_shorter_or_longer_than_listed_fails_and_leaves_nothing() {
    // the listing's size for the jar raised by 1, then lowered by 1: Failed { reason } naming BDMV/JAR/00000.jar and
    // both numbers; neither folder exists
}
#[test]
fn a_file_that_is_gone_fails_and_leaves_nothing() {
    // the jar removed after the listing: Failed { reason } starting "BDMV/JAR/00000.jar: "; neither folder exists
}
#[test]
fn a_stop_between_files_or_chunks_leaves_nothing() {
    // should_stop answers Some(Stop::Cancelled) from its third call on: Stopped(Stop::Cancelled); neither folder
    // exists. The same with OutOfTime. A 3 MiB file and a stop at the second chunk: the source is read no further
    // (the stop is asked at least once a MiB: count the calls).
}
#[test]
fn a_refused_name_keeps_nothing() {
    // a listing with "BDMV/JAR/../x.jar" added by hand: Failed { reason: "a file name the job does not copy: BDMV/JAR/../x.jar" }
}
#[cfg(unix)]
#[test]
fn a_read_only_disc_gives_copies_the_job_can_delete() {
    // the disc's files and folders made read-only (snapshot.rs' read_only_disc): Kept; fs::remove_dir_all(menu-files) is Ok
}
```

- [ ] **Step 2:** Run `cargo test -p lazymkv-tools --locked --offline menu_files`. Expected: they fail to compile.
- [ ] **Step 3: Implement** as the six points say.
- [ ] **Step 4:** Run the same command, then `cargo test -p lazymkv-tools -p lazymkv-capture --locked --offline`.
  Expected: PASS; `snapshot_output_is_pinned_byte_for_byte` passes untouched.
- [ ] **Step 5:** Commit `tools: the menu files' copy, whole or absent`.

### Task 3: The setting

**Files:**
- Modify: `crates/core/src/settings.rs`
- Modify: the eight files `crates/dev/src/cmd/decide/characterisation/*.json` (one line each)
- Modify: `docs/superpowers/specs/2026-10-04-lazymkv-design.md` (spec 14's table, one row)

**Interfaces:**
- Produces: `pub menu_agent_command: Vec<String>` on `Settings`, after `makemkv_min_version` and before `tool_paths`,
  default empty; it serialises as `"menu_agent_command":[]`. `validate` gains one problem:
  key `menu_agent_command`, text `menu_agent_command is set but its first item, the program, is empty`.

- [ ] **Step 1: Write the failing tests:** the default is empty (one line in
  `every_default_is_the_default_column_of_spec_14`); the pinned string of
  `the_defaults_serialise_as_spec_14s_keys_in_its_order` gains the key in its place; and

```rust
#[test]
fn menu_agent_command_reads_from_a_settings_file_and_its_program_may_not_be_empty() {
    let (settings, problems) =
        Settings::from_json(r#"{"keep_tuning_evidence":false,"menu_agent_command":["agent","--brief","{brief}"]}"#).unwrap();
    assert_eq!(settings.menu_agent_command, ["agent", "--brief", "{brief}"]);
    assert_eq!(problems, vec![]);
    for blank in [r#"[""]"#, r#"["  ","x"]"#] {
        let text = format!(r#"{{"keep_tuning_evidence":false,"menu_agent_command":{blank}}}"#);
        let (_, problems) = Settings::from_json(&text).unwrap();
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].key, "menu_agent_command");
    }
    assert!(Settings::from_json(r#"{"menu_agent_command":"agent"}"#).is_err());
}
```

- [ ] **Step 2:** Run `cargo test -p lazymkv-core --locked --offline settings`. Expected: FAIL.
- [ ] **Step 3: Implement** the field with a doc comment (what it is, that empty is off, that until step 5 a set
  command only makes a job keep the menu's files), the default, the rule. Add `"menu_agent_command": [],` by hand to
  each of the eight characterisation files, in the key's place, and change nothing else in them (as ruling T34-R18
  did). Add the row to spec 14's table, in the same place, in the table's own style.
- [ ] **Step 4:** Run `cargo test -p lazymkv-core -p lazymkv-dev --locked --offline`. Expected: PASS. Then the
  workspace run: any other test that pins a settings block is fixed by adding the key and nothing else (K4 otherwise).
- [ ] **Step 5:** Commit `settings: menu_agent_command, the agent mode's switch (empty is off)`.

### Task 4: The note

**Files:**
- Modify: `crates/core/src/review.rs`; every exhaustive match on `Note` the compiler names

**Interfaces:**
- Produces: `Note::MenuFilesNotKept`, spelled `menu_files_not_kept`, the last variant and the last of `Note::ALL`
  (now 17).

- [ ] **Step 1: Write the failing tests:** the round-trip test of the new spelling beside the existing ones, and the
  pinned length and order of `Note::ALL` with the new note last.
- [ ] **Step 2:** Run `cargo test -p lazymkv-core --locked --offline review`. Expected: FAIL.
- [ ] **Step 3: Implement.** No `note_detail` arm is needed: the engine gives this note its sentence (Task 5).
- [ ] **Step 4:** Run `cargo test -p lazymkv-core --locked --offline`, then the workspace run. Expected: PASS.
- [ ] **Step 5:** Commit `core: the note menu_files_not_kept`.

### Task 5: The engine keeps the files on both paths

**Files:**
- Create: `crates/engine/src/menu_keep.rs`
- Modify: `crates/engine/src/lib.rs` (the module), `crates/engine/src/arrival.rs` (`spawn_recording`),
  `crates/engine/src/owner.rs` (`start_recording`), `crates/engine/src/steps.rs` (`RealSteps::fingerprint`)
- Test: `crates/engine/src/menu_keep.rs` (unit), `crates/fake-tools/tests/engine_menu_files.rs` (new, whole jobs)

**Interfaces:**
- Consumes: Task 2's `keep_menu_files`, `MenuFilesKept`, `Stop`; Task 1's two caps; Task 3's
  `Settings::menu_agent_command`; Task 4's note; `tools::CancelToken`; `Store::job_log`; `Outbox::edit`;
  `RealSteps`' `log` and `post_edit`; `core::recording::files::FilesEntry`.
- Produces:

```rust
pub(crate) const MENU_FILES_SECONDS: u64 = 120;

/// What the caller writes: a line for job.log, and what to do with the job's menu_files_not_kept note.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct KeepReport { pub(crate) log: Option<String>, pub(crate) note: NoteChange }
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum NoteChange { Leave, Remove, Set(String) }

pub(crate) fn report(kept: &MenuFilesKept) -> KeepReport;                      // pure: the sentences below
pub(crate) fn keep_for_job(root: &Path, job_dir: &Path, settings: &Settings, cancel: &CancelToken) -> KeepReport;
pub(crate) fn apply_note(record: &mut JobRecord, change: NoteChange);          // keeps the notes sorted by note
```

`keep_for_job`: with `settings.menu_agent_command` empty it returns `{ log: None, note: Leave }` and touches nothing.
Otherwise it reads `<job_dir>/files.json` (unreadable, not a list, or a negative size: `Failed` with the reason
`files.json: <error>`), calls `keep_menu_files` with the two caps and a `should_stop` that answers `Cancelled` when
the token is cancelled and `OutOfTime` once `MENU_FILES_SECONDS` have passed since the call, inside
`catch_unwind` (a panic is `Failed` with the reason `it panicked: <text>`), and returns `report` of the outcome.

The sentences (sizes as MiB with one decimal; `<cap>` is `512 MiB`):

| Outcome | `job.log` | Note |
|---|---|---|
| `Kept` | `menu files: kept <n> files, <size>` | Remove |
| `AlreadyKept` | `menu files: already kept` | Remove |
| `NoJavaMenu` | `menu files: none kept, the disc has no Java menu` | Leave |
| `OverCap` | the note's sentence | Set: `the disc's menu files are <size> in <n> files, over the cap of <cap> or 4096 files, so none was kept and agent mode has nothing to read for this job` |
| `Failed` | the note's sentence | Set: `the disc's menu files could not be kept (<reason>), so agent mode has nothing to read for this job` |
| `Stopped(OutOfTime)` | the note's sentence | Set, as `Failed` with the reason `the copy took longer than 120 s` |
| `Stopped(Cancelled)` | `menu files: the copy was stopped` | Leave |

The two call sites, alike:
- **A new job** (`spawn_recording`): it gains the job's settings, the worker's cancel token (a clone of the one
  `start_recording` puts on the `Worker`), the `Arc<Store>` and the `Outbox`. After the snapshot succeeded and its
  fingerprint equals the arrival's, and before `StepDone` is sent: `keep_for_job`, the line to `store.job_log`, the
  note change through `outbox.edit` (so it is persisted with the `FingerprintDone` transition). A failed recording
  never reaches the copy.
- **A restart, a return, a Retry** (`RealSteps::fingerprint`): after `snapshot_aside` returned `Ok`: the same, with
  `self.log` and `self.post_edit`, the job's own settings and the step's cancel token.

On both paths nothing is posted when the token is cancelled at that moment: a recording whose result the owner will
drop as stale (a cancel, a removed disc) must leave no note change waiting for the job's next step.

- [ ] **Step 1: Write the failing unit tests** in `menu_keep.rs`: one test for each row of the table (`report` gives
  exactly that line and that note change; `Kept { files: 185, bytes: 13_631_488 }` reads
  `menu files: kept 185 files, 13.0 MiB`); `apply_note` sets, replaces the sentence of, and removes the one note and
  keeps the others sorted; `keep_for_job` with an empty command leaves a job folder that holds a Java disc's
  `files.json` byte for byte as it was and returns `{ None, Leave }`; `keep_for_job` with a cancelled token returns the
  stopped line and leaves no folder; a `files.json` that is not JSON gives the `Failed` sentence naming `files.json`.
- [ ] **Step 2:** Run `cargo test -p lazymkv-engine --locked --offline menu_keep`. Expected: FAIL to compile.
- [ ] **Step 3: Implement** `menu_keep.rs` and the two call sites.
- [ ] **Step 4: Write the whole-job tests** in `crates/fake-tools/tests/engine_menu_files.rs`, with the `Harness`
  as `engine_restart.rs` uses it (`volume_root` to add files before `insert`; settings as JSON with
  `"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1`; `ON` adds
  `"menu_agent_command": ["agent"]`). A Java disc is the synthetic disc plus `BDMV/BDJO/00000.bdjo`,
  `BDMV/JAR/00000.jar`, `BDMV/JAR/00000/a.png`, `BDMV/CLIPINF/00001.clpi`, `CERTIFICATE/id.bdmv`:

```rust
#[test] fn with_the_mode_off_a_java_disc_leaves_no_menu_files_no_line_and_no_note() {}
#[test] fn with_the_mode_on_a_java_disc_s_menu_files_are_in_the_job_folder_when_it_is_fingerprinted() {
    // run_until("Fingerprinted"); menu-files holds exactly the five paths with the disc's bytes; job.log has the
    // "kept 5 files" line once; the record has no menu_files_not_kept note; files.json, nav and meta.json are what
    // the same disc gives with the mode off (compare the three with a second harness run)
}
#[test] fn with_the_mode_on_a_disc_without_a_java_menu_keeps_nothing_and_notes_nothing() {}
#[test] fn a_padded_java_folder_keeps_nothing_notes_it_and_the_job_goes_on() {
    // the jar set_len to 600 MiB; Fingerprinted is reached; no menu-files; the note's detail starts "the disc's menu
    // files are 600.0 MiB in 5 files, over the cap of 512 MiB"
}
#[cfg(unix)]
#[test] fn an_unreadable_menu_file_keeps_nothing_notes_it_and_the_job_goes_on() {
    // the jar chmod 000 before insert (restored at the end); Fingerprinted is reached; neither folder; the note's
    // detail starts "the disc's menu files could not be kept (BDMV/JAR/00000.jar: "
}
#[test] fn a_restart_in_detected_keeps_the_kept_folder_and_removes_a_leftover() {
    // as a_restart_in_detected_after_a_finished_recording_fingerprints_again: the job put back in Detected with
    // menu-files there and a menu-files.lazymkv-new/stale added; restart; Fingerprinted is reached (the swap did not
    // fail); menu-files is byte for byte as before; the leftover is gone; job.log's last menu line is "already kept"
}
#[test] fn a_restart_in_detected_keeps_the_files_a_first_pass_could_not() {
    // first pass with the jar unreadable (note set); the jar made readable, the job put back in Detected, restart:
    // menu-files is there and the note is gone
}
```

- [ ] **Step 5:** Run `cargo test -p fake-tools --test engine_menu_files --locked --offline -- --test-threads=2`,
  then the workspace run. Expected: PASS, and no test that existed before changed its result.
- [ ] **Step 6:** Commit `engine: a job with agent mode on keeps the disc's menu files while it is Detected`.

### Task 6: The tuning share's mirror leaves the folder out

**Files:**
- Modify: `crates/engine/src/tuning.rs` (`refresh_skips`)
- Modify: `docs/superpowers/specs/2026-10-21-phase-2-engine-design.md` (part 7.1's tree and table: one row for
  `menu-files\`; part 7.5: one sentence that the copy leaves it out)

- [ ] **Step 1: Write the failing test** beside the refresh's tests: a job folder with `job.log`,
  `nav/BDMV/index.bdmv`, `menu-files/BDMV/JAR/00000.jar` and `menu-files.lazymkv-new/x`; after `refresh_recordings`
  the target holds the first two and neither menu folder, and its manifest lists neither.
- [ ] **Step 2:** Run `cargo test -p lazymkv-engine --locked --offline tuning`. Expected: FAIL.
- [ ] **Step 3: Implement:** `refresh_skips` also answers true for `MENU_FILES_DIR` and `MENU_FILES_NEW`. The two
  document lines.
- [ ] **Step 4:** Run the same command. Expected: PASS.
- [ ] **Step 5:** Commit `engine: the tuning share's copy of a job folder leaves the menu files out`.

### Task 7: The developer command, and the notes file's first half

**Files:**
- Modify: `crates/dev/src/cmd/menu.rs` (the verb `keep`, its usage and help, the invalid-choice line)
- Create: `docs/menu-agent/step-3-keep-menu-files.md`

**Interfaces:**
- Produces: `lazymkv-dev menu keep ROOT --out DIR`. It lists `ROOT` with `list_files`, runs `keep_menu_files` into
  `DIR` (which must exist) with the two caps and no stop, and prints one line: `kept <n> files, <size>, in <s> s`,
  `already kept`, `none kept: the disc has no Java menu`, `none kept: over the cap (<size> in <n> files)` or
  `none kept: <reason>`. Exit 0 for the first three, 1 for the others, 2 for a usage error as the other verbs.

- [ ] **Step 1: Write the failing tests** beside the verb's siblings: a made-up Java disc gives exit 0, the `kept 5
  files` line and the five paths under `DIR/menu-files`; a disc without a `.bdjo` gives exit 0 and the no-Java line; a
  padded disc gives exit 1 and the cap line; `-h` prints the verb's usage; the invalid-choice line names five verbs.
- [ ] **Step 2:** Run `cargo test -p lazymkv-dev --locked --offline menu`. Expected: FAIL.
- [ ] **Step 3: Implement.** Then write the notes file in the form of `docs/phase3/whole-disc-copy.md`: what the pull
  request delivers; how it looks to the owner (the setting, the folder, the five `job.log` lines, the note); the
  rulings KF-1 to KF-17 with the owner's answers to the three questions; the new sentences, numbered; known limits
  (KF-5 to KF-8, a read the system blocks on is not cut short by the 120 seconds, the copy's seconds are not yet
  measured on a disc). "Task by task", "The execution rulings", "The whole-branch review" and "Tests" are left as
  headings for Task 9.
- [ ] **Step 4:** Run the same command. Expected: PASS.
- [ ] **Step 5:** Commit `dev: menu keep runs the menu files' copy on any folder; the step's notes`.

### Task 8: The kept set of the real code equals the proof's (the controller, private)

- [ ] **Step 1:** Build `lazymkv-dev` (`cargo build -p lazymkv-dev --locked --offline`).
- [ ] **Step 2:** For each of the 13 discs: `lazymkv-dev menu keep <the Mac's working copy> --out <a new folder under
  ~/lazymkv-menu-spike/out/agent-mode-keep-files/kept/dNN>`. Every one must print `kept`.
- [ ] **Step 3:** For each disc compare the relative paths and SHA-256 of `kept/dNN/menu-files` with the menu files of
  the proof's tree for that disc (`…/agent-mode-trial/menu-run/disc/kept-dNN`, without what `is_nav_file` keeps and
  without `BDMV/STREAM`). They must be equal, 13 of 13: then the proof's replays hold for what the Rust code keeps.
- [ ] **Step 4:** Record the counts and the seconds in the ledger; remove `kept/` and the proof's trees. A difference
  is K1.

### Task 9: The whole-branch review, the notes, the stop (the controller)

- [ ] **Step 1:** The workspace run; record passed, failed, ignored against Task 0's baseline. `cargo clippy
  --workspace --all-targets --locked --offline -- -D warnings` as CI runs it.
- [ ] **Step 2:** The whole-branch review (opus), pointed at the five Review Focus lines, at "mode off is today", and
  at the two call sites being alike. One fix wave, one scoped re-review.
- [ ] **Step 3:** Finish the notes file: task by task with each commit, the execution rulings, the review, the tests'
  counts. Commit `docs: the notes of agent mode step 3`.
- [ ] **Step 4: The stop.** The owner gets: what was built, the counts, every ruling with its cost, and two
  questions: push the branch and open the pull request (CI then runs it on three systems, Windows for the first
  time), and question 3's real disc.

### Task 10: One real disc (the controller; only with the owner's yes)

What the yes must cover on the mini PC: a build of this branch in a folder of its own (as phase 3's trial builds
were made), one folder `C:\spike\menu-keep` that is deleted afterwards, and reads of the disc in the drive. Not
touched: `C:\lazymkv`, MakeMKV, the engine, any setting.

- [ ] **Step 1:** Before: at least 30 GiB free, no pending restart, no rip, transcode or other build running.
- [ ] **Step 2:** The owner puts one Blu-ray with a Java menu in the drive and says so.
- [ ] **Step 3:** `lazymkv-dev menu keep <drive>:\ --out C:\spike\menu-keep\1`, twice in a row into two folders
  (the second read is the system's cache; the first is the number). Record files, size and seconds. No disc title
  is written anywhere; the disc is "the acceptance disc".
- [ ] **Step 4:** Remove `C:\spike\menu-keep` and the build folder. Add the numbers to the notes file as one
  paragraph; commit `docs: the menu files' copy on one real disc`.
- [ ] **Step 5:** Report to the owner. Over 30 seconds for the first read is told as a finding with the question
  whether the 120-second cap and the place of the copy stay.

---

## The proof's result

13 discs, 317 entries (13 plain Plays and 304 choices), one run each, serial, on trees of only the kept set, in the
spike's sandbox on the Mac. The rule that built the trees is Task 1's, written in Python; Task 8 shows the Rust
code keeps the same files.

- **disc-08 (the first disc): 7 of 7 entries give the map's effect**, plain Play among them. Its tree holds 86 menu
  files, 23 navigation files and 60 stand-ins; it leaves out 84 files under `BDMV\BACKUP` and 2 under `BDMV\META`.
- **The other twelve discs: running** when this plan was committed (about three hours). The planner adds their
  counts here in a second commit. An entry that differs or has no effect is stop K1.
