# The Installer, Pull Request 1: Small Protections — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Status:** approved by the owner on 2026-12-29 ("Yes, with subagents"), with both recommended answers. Built by subagents, a review after each task.

**Goal:** lazymkv refuses a film folder that lies in its own folders or holds them, its logs stop growing, and the first start of a new version keeps a copy of the settings and records.

**Architecture:** The rule about folders is a function over names in `core`. The store applies it to `settings.json`, `settings_set` to a change, an approval to the folder it takes, and `check_value` to a folder that is only tried, where it also asks for the folder's real place. A log is turned over by one small function in `platform`, which the engine and the app share. The backup is a module of the engine that runs before the engine's first write, over a tar writer in `core`.

**Tech Stack:** Rust 1.100.1, the crates of today's `Cargo.lock`. No new crate, no new feature of `windows-sys`.

**Spec:** `docs/superpowers/specs/2026-12-29-installer-design.md` ("the design"), parts 6.1, 6.3 and 6.4, and part 8 where it speaks of them. The line numbers are those of main at `f14484e7`. Main has moved since (#132), so it is brought in before Task 1.

## What the owner is asked

Approving the plan is a yes to both.

1. **A record that can't be read.** The backup may meet a file that is damaged or that another program holds. The design only says that the engine does not start when the backup fails.
   - **Recommended: leave that one file out, name it in the log, and start.** Otherwise one damaged file of an old film would keep lazymkv from ever starting again. No room on the drive still stops the start.
   - *The other answer:* the engine does not start until every record can be read.
2. **GitHub.** One draft pull request from this branch with the design, this plan and the code, and pushes to it as the tasks need CI.
   - **Recommended: yes.** Merging stays your word.
   - *The other answer:* the two documents first, in a pull request of their own.

## Global Constraints

- No other part of the design is built here: no watcher, no `setup` command, no installer, no version notice.
- `v` stays 1. The new word `holds_lazymkv` is an addition; an older program shows the engine's own text for it.
- Sentences, letter for letter: "Please choose a folder outside lazymkv's own folder." (there already) and "lazymkv itself is inside this folder. Please choose another one." (new).
- The owner thread asks no disk and no share for a folder's real place. Only `check_value` does, inside its time limit.
- Limits: `engine.log` 10,000,000 bytes, `app.log` 2,000,000, `job.log` 5,000,000. Three backups.
- The backup never holds a recording, a log, a password or a copy of TMDb's or TheDiscDB's answers.
- Lines at most 120 columns, doc comments as each crate has them (`Def:`, `Use:`). A new `unsafe` needs a reason; none is expected.
- Tests first: each is seen to fail for the stated cause. The Mac's command prefix, `CARGO` below, is always typed in full: `env CI=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`.
- As few builds on the Mac as possible (the owner, 2026-12-27). A task builds the crates it changes, and of `fake-tools` only the test files it names. Never `--workspace`, no release build, no target folder shared with another worktree, none below 15 GB of free disk. The whole suite runs in CI. A reviewer builds nothing. The target folder is deleted after the merge.
- Commits: signed, the owner's identity, no agent lines, and none in the pull request's text. Nothing private in the repository: made-up folders and names only.
- Subagents get a model by name: Sonnet for Tasks 1, 3 and 4, Opus for Tasks 2 and 5 and for every review.

## Review Focus

1. A film is being ripped when its settings turn out to hold a refused folder: that film is still filed, and only the next disc waits, with the reason. (Task 2)
2. The power goes in the middle of a backup: the next start makes it anew, no half file counts as one of the three, and the records are as they were. (Task 5)
3. One record is damaged: the engine starts, the backup has the rest, and the log names the file. (Task 5)
4. Somebody has `engine.log` open in a way that forbids renaming: no line is lost, and the log is turned over as soon as it can be. (Task 3)
5. A film folder whose name only begins like lazymkv's own, such as `C:\ProgramData\lazymkv-films` or `D:\lazymkv2`: it is accepted. (Task 1)

## This plan's rulings (SP-R1 to SP-R14)

Rulings made while building are SP-E1 onwards, in the notes.

**Folders**

- **SP-R1.** The engine is told its own folders in `EngineConfig`, and no longer asks for the program's path at each check. A native run names three (the design, 6.1). The test harness names its data folder and a made-up `<root>/program`. Amended while building (SP-E2): when `bin` is at the top of a drive or a share, `bin` itself is the program's folder.
- **SP-R2.** The rule compares names by a function of its own. `path_inside` stays as it is: it also compares the final paths of films, and `folders.rs` counts a path's parts after it. So two of the user's folders that lie in each other through `..` are still not seen (`docs/phase5/app-engine.md`, "what the set-up has to know").
- **SP-R3.** "Inside" is looked for first, in all own folders, then "holds". The folder itself counts as inside.
- **SP-R4.** A leading `\\?\` or `\\.\`, also with `UNC\`, is taken off before names are compared.
- **SP-R5.** The real place is asked for a folder that is not on a share (`host_of` is None), and for lazymkv's own folders at the same time, since a temporary folder on Windows can have a short name in one and a long one in the other. If it can't be had, the name alone decides.
- **SP-R6.** `settings_set` lists the own-folder problems only when the other rules find nothing, as those come from `Settings::changed`, which knows no own folders.
- **SP-R7.** There is a fourth place, which the design does not name. A held film without a library folder takes the engine's when it is approved, and the settings' problems are not asked there. So a folder written into `settings.json` by hand would be refused for the next disc and still get this film. The approval is refused with the rule's sentence.

**Logs**

- **SP-R8.** The size is looked at before a line is added. So a file can be one line over its limit.
- **SP-R9.** The line that takes `job.log` to the limit or over it is written whole, and the note comes right after it, in one write. A `job.log` that was over the limit before this version gets no note.

**Backup**

- **SP-R10.** The version in a backup's name is the one its records come from. A missing `last-version.txt` means `0.0.0`: every build before this one has that number. A file that can't be read, or whose text can be no version, gives `unknown`.
- **SP-R11.** "Records" are the files of the list below, the settings included. With none of them there is no backup, only `last-version.txt`.
- **SP-R12.** `last-version.txt` is written after the backup. If either can't be written, the engine does not start, and a backup just made is taken away again, so that each new try does not add one. A file that can't be read, a folder that can't be listed and a name that `ustar_append` refuses are left out and logged (question 1). None of lazymkv's own names is refused.
- **SP-R13.** The newest three are found by the date in the name, not by the file's own date. Files with other names in `backups\` are never touched. Amended while building (SP-E4): the backup just made always stays and counts as one of the three.
- **SP-R14.** `folders.json` belongs to the list. It came to main with PU-7 while the design was written, which does not name it. Task 6 corrects the design.

## Files

| File | What |
|---|---|
| `crates/core/src/settings.rs` | `OwnFolder`, `own_folder`, `own_folder_problems` |
| `crates/core/src/check_text.rs` | `CheckCode::HoldsLazymkv` and its sentence |
| `crates/core/src/ustar.rs` | `ustar_append`, `ustar_end` |
| `crates/platform/src/lib.rs` | `append_rotated` |
| `crates/app-model/src/log.rs` | `app.log`'s limit |
| `crates/engine/src/own_folders.rs` (new) | `own_folders`: lazymkv's own folders of a native run |
| `crates/engine/src/backup.rs` (new) | the backup |
| `crates/engine/src/{lib,native,owner,store,check_value,selftest,testkit}.rs` | the places that use them |
| `crates/fake-tools/tests/{engine_checks,engine_file_phase,engine_ipc,engine_keep,engine_restart,whole_job}.rs` | tests with the whole engine |
| `docs/phase5/small-protections.md` (new), six older documents | Task 6 |

---

### Task 1: `core`: the rule about lazymkv's own folders

**Files:**
- Modify: `crates/core/src/settings.rs`, `crates/core/src/check_text.rs`, `crates/engine/src/selftest.rs` (the match at 347)
- Test: the `mod tests` of both `core` files

**Interfaces:**
- Produces:
  - `pub enum OwnFolder { Inside(String), Holds(String) }` (`Debug, Clone, PartialEq, Eq`), each with lazymkv's folder
  - `pub fn own_folder(root: &str, own: &[String]) -> Option<OwnFolder>`
  - `pub fn own_folder_problems(settings: &Settings, own: &[String]) -> Vec<SettingsProblem>`
  - `CheckCode::HoldsLazymkv`, the word `holds_lazymkv`

- [x] **Step 1: Write the failing tests** in `settings.rs`:

```rust
#[test]
fn a_folder_in_lazymkvs_own_or_around_it_is_known_by_name() {
    let own = [r"C:\Program Files\lazymkv", r"C:\ProgramData\lazymkv", r"C:\ProgramData\lazymkv-app"].map(String::from);
    let inside = |at: usize| Some(OwnFolder::Inside(own[at].clone()));
    let holds = |at: usize| Some(OwnFolder::Holds(own[at].clone()));
    for (root, found) in [
        (r"C:\Program Files\lazymkv", inside(0)),
        (r"c:/program files/LAZYMKV/bin/", inside(0)),
        (r"C:\ProgramData\lazymkv\jobs", inside(1)),
        (r"C:\ProgramData\lazymkv-app\x", inside(2)),
        (r"C:\", holds(0)),
        (r"C:\ProgramData", holds(1)),
        // Worked out as Windows does.
        (r"C:\Films\..\ProgramData\.\lazymkv\x", inside(1)),
        (r"C:\..\..\ProgramData\lazymkv", inside(1)),
        (r"C:\ProgramData\lazymkv. .\x", inside(1)),
        (r"C:\ProgramData\lazymkv\..\Films", None),
        (r"\\?\C:\ProgramData\lazymkv", inside(1)),
        (r"\\.\C:\ProgramData", holds(1)),
        // Names that only begin alike, other drives and other computers.
        (r"C:\ProgramData\lazymkv-films", None),
        (r"C:\ProgramData\lazymkv2", None),
        (r"D:\ProgramData\lazymkv", None),
        (r"D:\", None),
        (r"\\homeserver\C\ProgramData\lazymkv", None),
        ("", None),
        ("/", None),
    ] {
        assert_eq!(own_folder(root, &own), found, "{root}");
    }
    let shared = [r"\\homeserver\apps\lazymkv".to_string()];
    let up = Some(OwnFolder::Holds(shared[0].clone()));
    assert_eq!(own_folder(r"\\HOMESERVER\apps\films\..\..\..", &shared), up, "a share is the end of the way up");
    assert_eq!(own_folder(r"\\?\UNC\homeserver\apps\films\..\..\..", &shared), up);
    assert_eq!(own_folder(r"\\?\UNC\homeserver\apps\lazymkv\x", &shared), Some(OwnFolder::Inside(shared[0].clone())));
}

#[test]
fn each_folder_of_the_settings_is_held_to_the_rule() {
    let own = [r"C:\ProgramData\lazymkv".to_string()];
    let settings = Settings {
        staging_root: Some(r"C:\ProgramData\lazymkv\work".into()),
        movies_root: Some(r"D:\Movies".into()),
        tv_root: Some(r"C:\ProgramData".into()),
        tuning_root: Some(r"C:\ProgramData\lazymkv".into()),
        ..Settings::default()
    };
    let found = own_folder_problems(&settings, &own);
    let texts: Vec<(&str, &str)> = found.iter().map(|p| (p.key.as_str(), p.problem.as_str())).collect();
    assert_eq!(texts, [
        ("staging_root", r"staging_root C:\ProgramData\lazymkv\work is inside lazymkv's own folder C:\ProgramData\lazymkv: choose a folder outside it"),
        ("tv_root", r"tv_root C:\ProgramData holds lazymkv's own folder C:\ProgramData\lazymkv: choose another folder"),
        ("tuning_root", r"tuning_root C:\ProgramData\lazymkv is inside lazymkv's own folder C:\ProgramData\lazymkv: choose a folder outside it"),
    ]);
    assert_eq!(own_folder_problems(&settings, &[]), []);
}
```

In `check_text.rs`: the row `(FOLDERS, CheckCode::HoldsLazymkv, "lazymkv itself is inside this folder. Please choose another one.")` in `SENTENCES`, the word `"holds_lazymkv"` after `"inside_lazymkv"`, and `HoldsLazymkv` right after `InsideLazymkv` in the enum, in `ALL` (now 35) and in `place`, which moves the later numbers up by one.

- [x] **Step 2: Run them.** `CARGO test --locked --offline -p lazymkv-core settings::` and `... check_text::`. Expected: does not compile, `OwnFolder` and `HoldsLazymkv` not found.
- [x] **Step 3: Implement.** The names go through one private function, `fn worked_out(path: &str) -> Vec<&str>`: take the prefix off (SP-R4), split on `/` and `\`, then go through the parts. An empty part and `.` are dropped. `..` takes the last part away, but never the drive (one part) or the server and share (two parts, when the path began with two separators or with `UNC\` after its prefix). From every other part the dots and spaces at its end are dropped, and a part of which nothing is left counts as `.`. Compare as `path_inside` does, part by part without regard to ASCII case; a path without a part holds nothing. `own_folder_problems` goes in the settings' order: staging, movies, tv, tuning. In `check_text.rs` the arm for `HoldsLazymkv` stands beside the one at 321; the match ends in `_ => None`, so the compiler does not ask for it.
- [x] **Step 4: The match in `selftest.rs`** (347): `HoldsLazymkv` beside `InsideLazymkv`, a row that does not pass.
- [x] **Step 5: Run again,** and `CARGO check --locked --offline -p lazymkv-engine`. Expected: PASS, compiles.
- [x] **Step 6: Commit** `feat: a rule for folders inside and around lazymkv's own`.

### Task 2: engine: the rule in its three places, and the real place

**Files:**
- Create: `crates/engine/src/own_folders.rs`
- Modify: `crates/engine/src/lib.rs` (`EngineConfig`), `native.rs` (272), `testkit.rs` (768, `Folders`), `store.rs` (561), `owner.rs` (477, 4397, 5325, 6408, 6493, 6499), `check_value.rs`
- Test: `own_folders.rs`, `crates/fake-tools/tests/engine_checks.rs`, `engine_file_phase.rs`, `engine_ipc.rs`, `engine_keep.rs`

**Interfaces:**
- Consumes: Task 1; `lazymkv_tools::menu_run::places::real_path(&Path) -> Result<PathBuf, PathProblem>`, which gives `Unreal` for a place on the network; `lazymkv_platform::shares::host_of(&str) -> Option<String>`; `lazymkv_platform::win::program_data() -> Option<PathBuf>`.
- Produces:
  - `EngineConfig { pub own_folders: Vec<PathBuf>, .. }`
  - `pub(crate) fn own_folders(exe: Option<&Path>, data: &Path, app: Option<PathBuf>) -> Vec<PathBuf>`
  - `Store::with_own(self, own: &[PathBuf]) -> Store` and `Store::own(&self) -> &[String]`
  - `CheckEnv::check_value` and `make_folder` take `own: &[String]`

- [x] **Step 1: Write the failing tests.** In `own_folders.rs`, over joined paths, so that they run on three systems:

```rust
#[test]
fn a_release_is_its_folder_above_bin_and_a_build_is_its_own() {
    let (data, app) = (Path::new("data"), PathBuf::from("lazymkv-app"));
    let release = Path::new("lazymkv").join("bin").join("lazymkv-engine.exe");
    let build = Path::new("target").join("debug").join("lazymkv-engine.exe");
    assert_eq!(own_folders(Some(&release), data, Some(app.clone())), [PathBuf::from("lazymkv"), data.into(), app]);
    assert_eq!(own_folders(Some(&build), data, None), [Path::new("target").join("debug"), data.into()]);
    assert_eq!(own_folders(None, data, None), [data.to_path_buf()]);
}
```

`BIN` is compared without regard to case. In `engine_checks.rs`, three rows more in `each_folder_that_will_not_do_has_its_word`, with `let root = h.data().parent().unwrap().to_path_buf();`:

```rust
("movies_root", text(root.clone()), "holds_lazymkv"),
("tv_root", text(root.join("program").join("films")), "inside_lazymkv"),
("staging_root", text(h.library().join("..").join("..").join("data")), "inside_lazymkv"),
```

and a test of its own, with the helper `link` as `crates/ctl/src/menu_remove.rs:205` has it (a junction on Windows, a symbolic link elsewhere):

```rust
#[test]
fn a_folder_is_also_judged_by_its_real_place() {
    let h = Harness::new_scripted(vec![], settings());
    let (mut c, _) = opened(&h);
    let root = h.data().parent().unwrap().to_path_buf();
    for (target, word) in [(h.data().to_path_buf(), "inside_lazymkv"), (root, "holds_lazymkv"), (h.library().to_path_buf(), "ok")] {
        let at = beside(&h, &format!("link-to-{word}"));
        link(&target, &at);
        assert_eq!(tried_word(&mut c, "tv_root", &at.display().to_string()), word);
    }
    let answer = tried(&mut c, "tv_root", &beside(&h, "link-to-inside_lazymkv").display().to_string());
    assert_eq!(answer["ok"], json!(false));
}
```

In `engine_ipc.rs`:

```rust
#[test]
fn settings_set_refuses_a_folder_in_lazymkvs_own_and_one_around_it() {
    let h = Harness::new_scripted(vec![], json!({"movies_root": null, "tuning_root": null}));
    let root = h.data().parent().unwrap().to_path_buf();
    let before = fs::read(h.data().join("settings.json")).unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    for (key, value) in [("tv_root", h.data().join("films")), ("tuning_root", h.data().to_path_buf()),
        ("staging_root", root.join("program")), ("staging_root", root)] {
        match c.request("settings_set", json!({key: value.display().to_string()})) {
            Reply::Error { message, problems, .. } => {
                assert_eq!((message.as_str(), problems.len()), ("settings_set refused: 1 problems", 1));
                assert_eq!(problems[0].key, key);
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(fs::read(h.data().join("settings.json")).unwrap(), before);
}
```

In `engine_keep.rs`, beside `an_answer_that_opens_another_question_stops_the_next_disc_only`, the test `a_folder_of_lazymkvs_own_written_by_hand_stops_the_next_disc_only` (Review Focus 1). It goes as that one does:

1. `on(&[DISC], json!({}))`, `ProbeHold` on the rip of `KEY`, `DISC` in `tok0`, `hold.wait_reached()`.
2. `settings.json` read as a `Value`, `tuning_root` set to `<data>/tuning`, written back.
3. `disc-b` in `tok1`, a wait until `drives_json` has its fingerprint, then `hold.release()` and `wait_filed(&h, &id)`.
4. A wait until `engine_log()` contains `tok1: no job starts: the settings have a problem: tuning_root: `.
5. A new client's snapshot: `discs_waiting` has one entry with the drive `tok1`, the label `DISC-B` and a reason that begins with `a setting has a problem: tuning_root: tuning_root `; `problems` has the key `tuning_root`; `h.job_ids()` is `[id]`.

In `engine_file_phase.rs`, `a_folder_that_holds_the_jobs_staging_folder_is_refused` (2937) saves the harness's root as `movies_root`, which holds the data folder and is refused now. The film's staging folder moves one down: before `run_to`, `h.staging().join("work")` is made and saved as `staging_root`; `around` becomes `h.staging()`, and the sentence names `h.staging().join("work")`. Beside it a new test, `an_approval_takes_no_folder_of_lazymkvs_own` (SP-R7), with the same start:

1. `harness(&[], json!({"movies_root": null}))`, `run_to(&h, "NeedsReview")`, `h.settle()`.
2. `movies_root` written into `settings.json` by hand as `h.data().join("films")`.
3. The approval through `copy_client` is refused; the text begins with `movies_root <data>/films is inside lazymkv's own folder `.
4. The state, the count of transitions and the job's own settings are as before, and there is no `review.json`.

- [x] **Step 2: Run them.** `CARGO test --locked --offline -p lazymkv-engine --lib own_folders`, then `-p fake-tools --test engine_checks each_folder_that`, `a_folder_is_also`, `--test engine_ipc settings_set_refuses_a_folder`, `--test engine_keep a_folder_of_lazymkvs`, `--test engine_file_phase an_approval_takes_no`. Expected: the first does not compile. The others compile and fail: another word (`overlaps`, `missing`, `ok`) in place of the two, `settings_set` succeeds, `disc-b` starts a job, and the approval is taken.
- [x] **Step 3: `EngineConfig::own_folders`.** Native: `own_folders(current_exe, &data, program_data().map(|data| data.with_file_name("lazymkv-app")))`. The harness: the data folder and `<root>/program`, which it makes with its others. The function has no caller outside Windows, so it gets `#[cfg_attr(not(windows), allow(dead_code))]`, as `platform/src/drives.rs` has it. `Owner::own_folders` goes; its two uses take `self.store.own()`.
- [x] **Step 4: The store.** `with_own` keeps the folders as text. `settings_file` adds `own_folder_problems(&settings, &self.own)` after the settings' own problems, also for an absent file. A store without `with_own` has none, so its many tests stay.
- [x] **Step 5: `settings_set` and the approval.** After `changed` gave `Ok(settings)`: if `own_folder_problems` finds any, the reply is the one of `ChangeRefused::Problems` and nothing is written. `take_missing_folder` (4397) asks `own_folder_problems` right after its `validate`, in the same way: the first problem that the job's own settings did not have is its Err.
- [x] **Step 6: `check_value`.** `refused_by_name` asks `own_folder`: `Inside` keeps its word and detail, `Holds` gives `HoldsLazymkv` with `{root} holds lazymkv's own folder {mine}`. `tried_folder`'s work begins with the real place (SP-R5): `real_path` of the root when `host_of(&root)` is None, and of each own folder, whose name stays when it has none. A match gives the same two words, with the detail `{root} is really {real}, ` and then `inside` or `around lazymkv's own folder {mine}`. The real place is asked before `folder_check`, which writes a file.
- [x] **Step 7: Run them again,** with `--test engine_file_phase a_folder_that`, and `CARGO test --locked --offline -p lazymkv-engine --lib check_value`, `... store::`. Expected: PASS.
- [x] **Step 8: Commit** `feat: settings refuse lazymkv's own folders and the folders around them`.

### Task 3: the logs' limits

**Files:**
- Modify: `crates/platform/src/lib.rs`, `crates/engine/src/store.rs` (223, 586), `crates/app-model/src/log.rs`
- Test: in the same files

**Interfaces:**
- Produces: `pub fn append_rotated(file: &Path, previous: &Path, limit: u64, text: &[u8]) -> io::Result<()>` in `lazymkv_platform`.

- [x] **Step 1: Write the failing tests.** `platform`:

```rust
#[test]
fn a_full_log_becomes_the_previous_one() {
    let scratch = Scratch::new("rotated");
    let (file, previous) = (scratch.0.join("a.log"), scratch.0.join("a.previous.log"));
    let add = |text: &str| append_rotated(&file, &previous, 4, text.as_bytes()).unwrap();
    let read = |path: &Path| fs::read_to_string(path).unwrap_or_default();
    add("ab\n");
    add("cd\n");
    assert_eq!((read(&file), read(&previous)), ("ab\ncd\n".to_string(), String::new()), "one line over is fine");
    add("ef\n");
    assert_eq!((read(&file), read(&previous)), ("ef\n".to_string(), "ab\ncd\n".to_string()));
    add("gh\n");
    add("ij\n");
    assert_eq!((read(&file), read(&previous)), ("ij\n".to_string(), "ef\ngh\n".to_string()), "the older one goes");
}

/// A folder in the place of the previous log lets nothing be moved there.
#[test]
fn a_log_that_cannot_be_turned_over_goes_on_until_it_can() {
    let scratch = Scratch::new("rotated-later");
    let (file, previous) = (scratch.0.join("a.log"), scratch.0.join("a.previous.log"));
    let add = |text: &str| append_rotated(&file, &previous, 4, text.as_bytes()).unwrap();
    fs::create_dir_all(previous.join("in the way")).unwrap();
    add("abcd\n");
    add("ef\n");
    assert_eq!(fs::read_to_string(&file).unwrap(), "abcd\nef\n");
    fs::remove_dir_all(&previous).unwrap();
    add("gh\n");
    assert_eq!(fs::read_to_string(&file).unwrap(), "gh\n");
    assert_eq!(fs::read_to_string(&previous).unwrap(), "abcd\nef\n");
}
```

`store.rs`, with files made long by `File::set_len`:

```rust
#[test]
fn engine_log_is_turned_over_at_ten_megabytes() {
    let tmp = Temp::new("log-limit");
    let store = store_in(&tmp.0);
    fs::File::create(tmp.0.join("engine.log")).unwrap().set_len(9_999_999).unwrap();
    store.log("fits");
    assert!(!tmp.0.join("engine.previous.log").exists());
    store.log("new");
    assert_eq!(fs::read_to_string(tmp.0.join("engine.log")).unwrap(), "7 new\n");
    assert_eq!(fs::metadata(tmp.0.join("engine.previous.log")).unwrap().len(), 9_999_999 + "7 fits\n".len() as u64);
}

#[test]
fn job_log_ends_at_five_megabytes_with_one_line() {
    let tmp = Temp::new("job-log-limit");
    let store = store_in(&tmp.0);
    let path = store.job_dir("a-1").join("job.log");
    store.job_log("a-1", "first");
    fs::OpenOptions::new().write(true).open(&path).unwrap().set_len(4_999_998).unwrap();
    store.job_log("a-1", "last");
    let written = fs::read(&path).unwrap();
    assert!(written.starts_with(b"first\n"));
    let end = "last\nThis log has reached its limit of 5 MB. Nothing more is written here.\n";
    assert_eq!(&written[4_999_998..], end.as_bytes());
    store.job_log("a-1", "lost");
    assert_eq!(fs::read(&path).unwrap().len(), written.len());
}
```

`app-model`: `a_full_log_is_kept_aside`, the same as the engine's with `AppLog::start`, 2,000,000 bytes and `app.previous.log`.

- [x] **Step 2: Run them.** `CARGO test --locked --offline -p lazymkv-platform --lib --features fakes log`, `-p lazymkv-engine --lib store::`, `-p lazymkv-app-model log::`. Expected: `append_rotated` not found, then no `engine.previous.log`, and a `job.log` without its last line.
- [x] **Step 3: Implement `append_rotated`.** If `file` has `limit` bytes or more, `fs::rename` it over `previous`, whose failure is ignored. Then open, append, one `write_all`. No lock and no kept handle: `AppLog` is used from a panic hook.
- [x] **Step 4: Use it** in `Store::log` (still under the console's lock) and `AppLog::line`. `AppLog::start` still begins a new file. `job_log`: return when the file has 5,000,000 bytes or more, else SP-R9. The constants stand beside `ENGINE_LOG` and `JOB_LOG`; the doc comments say the limit.
- [x] **Step 5: Run again.** Expected: PASS, also `a_console_that_takes_no_output_never_holds_up_engine_log` and `a_log_that_cannot_be_kept_aside_is_continued`.
- [x] **Step 6: Commit** `feat: the logs have a size limit`.

### Task 4: `core`: a writer for tar files

**Files:**
- Modify and test: `crates/core/src/ustar.rs`

**Interfaces:**
- Consumes in tests: `testsupport::ustar_build(&[(&str, &[u8])]) -> Vec<u8>`, which is written apart from this one and stays.
- Produces:
  - `pub fn ustar_append(archive: &mut Vec<u8>, name: &str, modified_unix: u64, data: &[u8]) -> Result<(), String>`
  - `pub fn ustar_end(archive: &mut Vec<u8>)`

- [x] **Step 1: Write the failing tests:**

```rust
#[test]
fn an_archive_is_written_as_the_test_kit_writes_one() {
    let long = [7u8; 513];
    let entries: [(&str, &[u8]); 3] = [("settings.json", b"{}"), ("jobs/a-1/state.json", &long), ("empty", b"")];
    let mut archive = Vec::new();
    for (name, data) in entries {
        ustar_append(&mut archive, name, 0, data).unwrap();
    }
    ustar_end(&mut archive);
    assert_eq!(archive, ustar_build(&entries));
}

#[test]
fn an_entry_has_its_time() {
    let mut archive = Vec::new();
    ustar_append(&mut archive, "a", 1_798_546_503, b"").unwrap();
    assert_eq!(&archive[136..148], b"15314722107\0");
}

#[test]
fn a_name_that_does_not_fit_adds_nothing() {
    let mut archive = Vec::new();
    for name in ["", "Ä.json", &"a".repeat(101)] {
        assert!(ustar_append(&mut archive, name, 0, b"x").is_err(), "{name}");
        assert_eq!(archive, b"");
    }
    ustar_append(&mut archive, &"a".repeat(100), 0, b"x").unwrap();
}
```

- [x] **Step 2: Run them.** `CARGO test --locked --offline -p lazymkv-core ustar::`. Expected: `ustar_append` not found.
- [x] **Step 3: Implement.** The header's fields are those of `ustar_build` (mode `0000644`, owner and group 0, type `0`, `ustar\0`, `00`), with the time as eleven octal digits. A name has 1 to 100 bytes of ASCII, with `/` between folders. Data of 8 GiB or more is refused too. The module's first comment now says that it reads and writes.
- [x] **Step 4: Run again.** Expected: PASS.
- [x] **Step 5: Commit** `feat: core writes tar files`.

### Task 5: engine: the backup before a new version's first start

**Files:**
- Create: `crates/engine/src/backup.rs`
- Modify: `crates/engine/src/lib.rs` (the module), `owner.rs` (465 to 487), `testkit.rs` (`Folders::harness`)
- Test: `backup.rs`, `native.rs`, `crates/fake-tools/tests/engine_restart.rs`, `whole_job.rs` (251)

**Interfaces:**
- Consumes: Task 4; `write_atomic`, `TEMP_SUFFIX`; `Host::now_ms`, `Host::local_time` (`yyyy-MM-dd HH:mm:ss.fff`); the file names in `store.rs`, made `pub(crate)`.
- Produces: `pub(crate) fn before_start(data: &Path, version: &str, local_time: &str) -> io::Result<Vec<String>>`: the lines for `engine.log`. `pub(crate) const LAST_VERSION_FILE: &str = "last-version.txt"`, `BACKUPS_DIR: &str = "backups"`.

**What is kept:** `settings.json`, `drives.json`, `folders.json`, the files right in `remembered\` and `sessions\` that end in `.json`, and of each folder in `jobs\` the files `settings.json`, `state.json`, `transitions.jsonl`, `review.json`, `review-labels.json`. Each under its path from the data folder, with `/`, and the file's own time, in the order of names.

- [x] **Step 1: Write the failing tests** in `backup.rs`:

```rust
const AT: &str = "2026-12-29 14:15:03.120";
const KEPT: [&str; 10] = ["drives.json", "folders.json", "jobs/a-1/review-labels.json", "jobs/a-1/review.json",
    "jobs/a-1/settings.json", "jobs/a-1/state.json", "jobs/a-1/transitions.jsonl", "remembered/A.json",
    "sessions/tv-1-s01.json", "settings.json"];
const LEFT: [&str; 7] = ["engine.log", "start-refused.json", "jobs/a-1/scan.txt", "jobs/a-1/job.log",
    "jobs/a-1/tmdb-record.json", "jobs/a-1/state.json.lazymkv-tmp", "remembered/notes.txt"];

/// A data folder with every file above, each holding its own name.
fn data_folder(tag: &str) -> Scratch;
/// The names in `<data>/backups`, sorted; none when it is not there.
fn backups(data: &Path) -> Vec<String>;
/// What the system's own `tar` takes out of a copy of `archive` in a scratch folder of its own: each file's path with
/// `/`, and its text.
fn unpacked(archive: &Path) -> BTreeMap<String, String>;

#[test]
fn another_version_keeps_the_settings_and_records() {
    let s = data_folder("backup");
    fs::write(s.0.join("last-version.txt"), "0.1.0\r\n").unwrap();
    let lines = before_start(&s.0, "0.2.0", AT).unwrap();
    let name = "0.1.0-2026-12-29-141503.tar";
    assert_eq!(lines, [format!("the settings and records of version 0.1.0 are kept in backups/{name}")]);
    assert_eq!(backups(&s.0), [name]);
    let expected: BTreeMap<_, _> = KEPT.map(|file| (file.to_string(), file.to_string())).into();
    assert_eq!(unpacked(&s.0.join("backups").join(name)), expected);
    assert_eq!(fs::read_to_string(s.0.join("last-version.txt")).unwrap(), "0.2.0\n");
    assert_eq!(before_start(&s.0, "0.2.0", AT).unwrap(), Vec::<String>::new(), "once for each version");
    assert_eq!(backups(&s.0).len(), 1);
}

#[test]
fn records_without_a_version_are_of_a_build_before_the_first_release() {
    let s = data_folder("backup-first");
    before_start(&s.0, "0.0.0", AT).unwrap();
    assert_eq!(backups(&s.0), ["0.0.0-2026-12-29-141503.tar"]);
    for text in ["..\\x", "", "1.0.0 beta", &"1".repeat(41)] {
        fs::write(s.0.join("last-version.txt"), text).unwrap();
        before_start(&s.0, "0.0.0", AT).unwrap();
        assert!(backups(&s.0).contains(&"unknown-2026-12-29-141503.tar".to_string()), "{text}");
    }
}

#[test]
fn an_empty_data_folder_gets_no_backup() {
    let s = Scratch::new("backup-empty");
    let data = s.0.join("data");
    assert_eq!(before_start(&data, "0.2.0", AT).unwrap(), Vec::<String>::new());
    assert!(!data.join("backups").exists());
    assert_eq!(fs::read_to_string(data.join("last-version.txt")).unwrap(), "0.2.0\n");
}

#[test]
fn the_newest_three_stay_and_strangers_are_left_alone() {
    let s = data_folder("backup-three");
    let dir = s.0.join("backups");
    fs::create_dir(&dir).unwrap();
    let old = ["0.9.0-2026-10-01-080000.tar", "0.10.0-2026-10-02-080000.tar", "0.8.0-2026-10-03-080000.tar"];
    let half = "0.7.0-2026-10-04-080000.tar.lazymkv-tmp";
    for name in old.iter().copied().chain([half, "mine.tar", "0.9.0-old.tar"]) {
        fs::write(dir.join(name), "x").unwrap();
    }
    fs::write(s.0.join("last-version.txt"), "0.10.0").unwrap();
    before_start(&s.0, "0.11.0", AT).unwrap();
    let mut expected = vec!["0.10.0-2026-12-29-141503.tar", old[1], old[2], "mine.tar", "0.9.0-old.tar"];
    expected.sort();
    assert_eq!(backups(&s.0), expected);
}

#[test]
fn a_file_that_cannot_be_read_is_left_out_and_named() {
    let s = data_folder("backup-damaged");
    let damaged = s.0.join("jobs").join("a-1").join("review.json");
    fs::remove_file(&damaged).unwrap();
    fs::create_dir(&damaged).unwrap();
    let strange = s.0.join("remembered").join("Ä.json");
    fs::write(&strange, "x").unwrap();
    let lines = before_start(&s.0, "0.2.0", AT).unwrap();
    assert_eq!(lines.len(), 3, "{lines:?}");
    for (line, file) in lines[1..].iter().zip([damaged, strange]) {
        assert!(line.starts_with(&format!("left out of the backup: {}: ", file.display())), "{lines:?}");
    }
    assert_eq!(unpacked(&s.0.join("backups").join("0.0.0-2026-12-29-141503.tar")).len(), KEPT.len() - 1);
}

#[test]
fn without_a_backup_nothing_else_is_written() {
    let s = data_folder("backup-refused");
    fs::write(s.0.join("last-version.txt"), "0.1.0\n").unwrap();
    fs::write(s.0.join("backups"), "a file in the way").unwrap();
    let error = before_start(&s.0, "0.2.0", AT).unwrap_err().to_string();
    let said = "the settings and records could not be backed up before the first start of version 0.2.0, and nothing \
                was changed: ";
    assert!(error.starts_with(said) && error.contains("backups"), "{error}");
    assert_eq!(fs::read_to_string(s.0.join("last-version.txt")).unwrap(), "0.1.0\n");
}

/// Otherwise each try to start would add a whole backup.
#[test]
fn a_version_that_cannot_be_noted_leaves_no_backup() {
    let s = data_folder("backup-unnoted");
    fs::create_dir(s.0.join("last-version.txt")).unwrap();
    assert!(before_start(&s.0, "0.2.0", AT).is_err());
    assert_eq!(backups(&s.0), Vec::<String>::new());
    assert_eq!(fs::read_to_string(s.0.join("jobs/a-1/state.json")).unwrap(), "jobs/a-1/state.json");
}
```

`unpacked` runs `tar -xf <name>` in that folder, by a relative name, and asks for success. The copy itself is not in the answer. On Windows the program is `%SystemRoot%\System32\tar.exe`: Git's own `tar`, which can come first in `PATH`, takes `C:` for a computer.

In `engine_restart.rs`, with `use lazymkv_core::ustar::ustar_entry;`:

```rust
#[test]
fn a_new_versions_first_start_keeps_the_records_as_they_were() {
    let h = harness(&["movie-direct"], settings());
    let kept = || fs::read_dir(h.data().join("backups")).map_or(0, |dir| dir.count());
    h.insert("tok0", DISC);
    h.run_until("Ripping");
    assert_eq!(kept(), 0, "the harness's version is the last one");
    let dir = h.job_dir(&only_job(&h));
    let before = fs::read(dir.join("transitions.jsonl")).unwrap();
    fs::write(h.data().join("last-version.txt"), "0.0.9\n").unwrap();
    h.restart();
    h.run_until("Filed");
    assert_ne!(fs::read(dir.join("transitions.jsonl")).unwrap(), before);
    let file = fs::read_dir(h.data().join("backups")).unwrap().next().unwrap().unwrap();
    assert!(file.file_name().to_str().unwrap().starts_with("0.0.9-"));
    let archive = fs::read(file.path()).unwrap();
    assert_eq!(ustar_entry(&archive, "transitions.jsonl"), Ok(Some(&before[..])));
    let log = h.engine_log();
    let this_start = log.rsplit_once("engine started (lazymkv ").unwrap().1;
    let next = this_start.lines().nth(1).unwrap();
    assert!(next.contains("the settings and records of version 0.0.9 are kept in backups/"), "{next}");
    h.restart();
    assert_eq!(kept(), 1);
}
```

In `native.rs` (Windows' CI): `a_failed_backup_leaves_its_reason`. A data folder made with `with_old_reason`, a `settings.json` holding `{}` and a file named `backups`; `running` with `test_options`; exit code 1, `read_start_refused(&data)` has the text on standard error, which holds `could not be backed up`; there is no `engine.log`.

- [x] **Step 2: Run them.** `CARGO test --locked --offline -p lazymkv-engine --lib backup::`. Expected: does not compile, `before_start` not found.
- [x] **Step 3: Implement `backup.rs`.** The order is: read the last version (SP-R10; a version has 1 to 40 of `0-9A-Za-z.+-`), return if the file is there and names this one, collect the files (SP-R11, SP-R12), `write_atomic` the archive, `write_atomic` `last-version.txt` (SP-R12), then delete what is too much. A name of a backup is `<anything>-yyyy-MM-dd-HHmmss.tar`; with `TEMP_SUFFIX` after it, it is one that a crash left, and goes. What can't be deleted is a line in the log. An unreadable or missing file is told apart: a missing one is no news.
- [x] **Step 4: Call it** at the top of `start_until`, before the console's mirror and the store: nothing may write to the data folder before it. Its lines are logged right after `engine started`. An error is `start_until`'s own, and `native.rs` then leaves it as `start-refused.json`, as it does today.
- [x] **Step 5: The harness** writes `last-version.txt` with `VERSION` beside `settings.json`, so that no other test makes a backup; `native_with` (`testkit.rs:1760`), which empties the data folder, writes it again too. `whole_job.rs:251` gets `"last-version.txt"` in its set.
- [x] **Step 6: Run** `CARGO test --locked --offline -p lazymkv-engine --lib backup::` and `-p fake-tools --test engine_restart a_new_versions`. Expected: PASS.
- [x] **Step 7: Commit** `feat: a new version keeps the settings and records before its first start`.

### Task 6: documents, review, ready

- [ ] **Step 1: Notes** in `docs/phase5/small-protections.md`: what was built, the rulings SP-R and SP-E, how a backup is put back by hand (stop the engine, unpack the file into the data folder with `tar -xf`, write the older version into `last-version.txt`, start that version), that a job's `folder.json` is not kept because the choice is also in `review.json` and `folders.json`, what CI measured, and what pull requests 2 to 6 take: `Store::own`'s folders for Setup's check, `last-version.txt` for `setup check`, `backups\`, `last-version.txt` and `engine.previous.log` for the list of what the engine writes.
- [ ] **Step 2: Older documents.**
  - The design: 6.1's "Where" gets the fourth place (SP-R7), 6.3's list gets `folders.json`, its "If it fails" gets the answer to question 1, and part 15 points to SP-R1 to SP-R14 here.
  - `docs/phase5/app-engine.md`: `holds_lazymkv` in the two tables of words (100, 104) and in the sentences (after 161); "In which order a folder is judged" (242) gets the real place and the three own folders; "what the set-up has to know" (420) says what is seen through now and what is not.
  - `docs/superpowers/specs/2026-10-21-phase-2-engine-design.md`: 3.5 gets the log's limit, `last-version.txt` and `backups\`; the table of paths (545) gets the three; the row of `job.log` (7.1) its limit.
  - `docs/superpowers/specs/2026-10-04-lazymkv-design.md`: part 7 (which folders are refused), 10 (the backup, the logs' limit), 14 (the four folder settings). PU-10's paragraph and the phase table are left to the app design session, which gets one line in the shared notes.
  - `docs/phase5/app-shell.md` (51): `app.previous.log` is the last run's log, or the earlier part of a long run's.
  - `docs/privacy.md` (127): "the settings, logs and job records of lazymkv stay on this PC", and one sentence more: the first start of a new version keeps a copy of the settings and records there, the newest three.
- [ ] **Step 3: A review of the whole branch** by a fresh Opus reviewer with this plan and the design's three parts. It builds nothing. Fix what is real.
- [ ] **Step 4:** Commit, push, CI green on three systems. Then ask the owner to mark the pull request ready and to merge it.

## Overlaps with other pull requests

| Pull request | What meets |
|---|---|
| FFmpeg in place of mkvmerge (#130) | None of this plan's files on 2026-12-29 |
| Passes that can change nothing are skipped (#132) | Merged on 2026-12-29. `crates/engine/src/lib.rs` and `whole_job.rs` have moved lines |
| Rust 1.101.0 (#113) | Nothing here depends on it |
| The app's status page (its pull request 3) | `app-model`. It shows `holds_lazymkv` through `check_text` without a change of its own |

## What only GitHub's CI can check

- `native.rs`: the three own folders of a real run, and the reason that a failed backup leaves.
- A junction and a short name such as `RUNNER~1`, which GitHub's temporary folder has.
- That Windows' own `tar` reads the backup.
- Today's whole suite on three systems with a harness that has one folder and one file more.

**Not even CI can check:** a drive letter made with `subst`, a mapped network drive, and a full drive. The first two are looked at on the mini PC with pull request 6.
