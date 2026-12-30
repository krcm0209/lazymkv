# Who May Write in lazymkv's Own Folders. Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The engine, the desktop app and Setup refuse a folder of lazymkv's own that anybody but Administrators and
SYSTEM may change, or that holds something they may change.

**Architecture:** A plain function in `security.rs` judges an access list. `win/folder.rs` reads each entry's kind, owner
and list through one open handle and asks it. The app asks the same look for the reason of a failed start.

**Tech Stack:** Rust (the workspace toolchain, no new crate), `windows-sys`.

**Spec:** `docs/superpowers/specs/2026-12-30-folder-safety-design.md` ("the design"). The owner approved it on 2026-12-30
with all four recommended answers.

## Global Constraints

- Nothing says how the gap could be used. Title and text of the pull request say what is protected and no more.
- Cargo on the Mac, below called `CARGO`: `env CI=1 RUSTUP_AUTO_INSTALL=0 CARGO_INCREMENTAL=0
  CARGO_PROFILE_DEV_DEBUG=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`.
  Only `-p` for the crates that change, always `--locked --offline`, never `--workspace`, no target folder of another
  worktree. Stop below 15 GB of free disk. The Mac type-checks Windows code with `--target x86_64-pc-windows-msvc`;
  its tests run in CI alone.
- Commits are signed through the global git config as it stands, with no line that credits an agent. Before each one
  `scripts/phase0/check-names.sh` runs with the main checkout's `scripts/phase0/box.env` loaded.
- No host, path, user name or disc title of the owner goes into the repository. Texts for the user say "movie".
- The draft pull request and the listing on the mini PC are approved. The merge needs the owner's word by name.

## Rulings of this plan

| | Ruling, and what it costs if it is wrong |
|---|---|
| R1 | **Kind, owner and list come from one open handle** that asks for the right to read them and follows no link. This amends FS-2 and FS-5, which took a second call by the path: such a call follows a link before it is known to be one. If wrong: the error of an entry that can't be read reads a little differently. |
| R2 | **An entry of an unknown type has no account and no rights** in what the reader gives; the rule refuses it by its type alone. If wrong: nothing passes that should not. |
| R3 | **What to do stands in the app's reason itself**, in `win/client.rs`, since the page shows a reason as it is. If wrong: one sentence moves. |

## Review Focus

| | What could go wrong | Pinned by |
|---|---|---|
| 1 | An installation of today is refused after an update. | Task 2 `a_restart_accepts_the_entries_its_own_token_wrote_below`, Task 4's look after each native run |
| 2 | A backup put back by hand is refused. | Task 4 `a_backup_put_back_by_hand_passes_the_look` |
| 3 | A link in the folder whose target is gone is passed over while the engine writes. | Task 2 `the_look_refuses_what_the_engine_refuses`, a junction to nothing |
| 4 | The look fails while a working engine makes and deletes files. | `the_look_passes_while_the_engine_writes`, as it is |
| 5 | The page shows an old reason of the file for a folder that is refused now. | Task 3 `a_refused_folder_is_the_reason_and_its_file_is_not_read` |

---

### Task 1: The rule

**Files:** Modify and test `crates/platform/src/security.rs`.

**Interfaces, produced:**

```rust
pub(crate) struct AclEntry { pub(crate) kind: u8, pub(crate) flags: u8, pub(crate) mask: u32, pub(crate) sid: String }
/// The words that follow the path in a refusal, or None when the list is fine.
pub(crate) fn list_fault(list: Option<&[AclEntry]>) -> Option<String>
```

- [ ] **Step 1:** Tests, all in terms of `list_fault`: `folder_sddl`'s three entries pass; `None` gives "has no access
  list, so every program can change it"; an empty list passes; each of the 32 bits alone, for the user, another user, the
  Users group and CREATOR OWNER, passes when it is in `READ_EXECUTE`, 0x8000_0000 or 0x2000_0000, and else gives "can be
  changed by *SID*, which is neither Administrators nor SYSTEM"; with every flag byte of `[0, 0x0B, 0x10, 0x1B]` the
  answer is the same; Administrators and SYSTEM may have every bit; a forbidding entry (type 1) with every bit passes;
  types 2, 5, 9 and 255 give "has an access list that can't be judged"; the first of two bad entries is named.
- [ ] **Step 2:** `CARGO test -p lazymkv-platform --locked --offline security` fails to compile for want of `list_fault`.
- [ ] **Step 3:** Write both, right after `owner_allowed`. `AclEntry` moves here from `win/token.rs`.
- [ ] **Step 4:** The same command passes.

### Task 2: The folder check

**Files:** Modify and test `crates/platform/src/win/folder.rs`, `win/token.rs`; modify `win/mod.rs`, `win/host.rs`,
`crates/platform/src/setup.rs` (the words on `hold_folder`).

**Interfaces, produced:** in `win/token.rs`

```rust
/// The owner and the access list of the file or folder `handle`, open with READ_CONTROL. No list at all is None.
pub(crate) fn owner_and_list(handle: HANDLE) -> io::Result<(String, Option<Vec<AclEntry>>)>
```

The public functions of `win/folder.rs` keep their signatures. `folder_changeable` goes.

- [ ] **Step 1:** Tests in `win/folder.rs`, with `set_owner` and `replace_list`:
  - `a_folder_that_others_can_change_is_refused_and_keeps_its_list`: the folder open to Everyone. The whole sentence is
    "*path* can be changed by S-1-1-0, which is neither Administrators nor SYSTEM; the engine will not use it (design
    part 3.5)", for the app's folder with "the app". Owner and list are as before.
  - `an_entry_that_others_can_change_is_refused_at_any_depth`: a file, a folder, and a file three levels down, each with
    one entry of its own for Users; the sentence ends "the engine will not use the data folder *folder* (design part
    3.5)"; all lists stay.
  - `a_folder_without_a_list_or_with_an_unknown_entry_is_refused`: a null list, and one with a conditional entry
    (`D:P(A;;FA;;;SY)(A;;FA;;;BA)(XA;;FR;;;WD;(Title=="x"))`).
  - Starting, looking and holding give the same words for all of these.
  - `the_look_is_timed_over_5000_files` prints how long the look takes; it asserts only `Ok(())`.
- [ ] **Step 2:** The three tests that expect a changeable folder to pass, and the five that begin with an open one,
  change as the design's part 7 says.
- [ ] **Step 3:** Write it. One `struct Seen { metadata, owner, list }` read by `see(path)`; order of the reasons: a link,
  the owner, the list.
- [ ] **Step 4:** `CARGO check -p lazymkv-platform --tests --target x86_64-pc-windows-msvc --locked --offline` is clean.

### Task 3: What the user reads

**Files:** Modify and test `crates/platform/src/win/client.rs`, `crates/ctl/src/setup/check.rs`,
`crates/ctl/src/setup/mod.rs`; modify `win/mod.rs`, `crates/ui/src/release.rs`.

**Interfaces, produced:** `pub fn why_no_engine(version: &str, now_unix: u64) -> Option<StartRefused>` in `win`.

- [ ] **Step 1:** Tests: `a_refused_folder_is_the_reason_and_its_file_is_not_read` and
  `a_good_folder_gives_what_its_file_says` in `win/client.rs`; the two Setup sentences of the design's part 4 in
  `check.rs` and `mod.rs`.
- [ ] **Step 2:** `CARGO test -p lazymkv-ctl --locked --offline setup` fails on the two sentences.
- [ ] **Step 3:** Write it. `read_refusal` in `release.rs` calls the new function.
- [ ] **Step 4:** The same command passes; the check for Windows is clean for `lazymkv-platform` and `lazymkv-ctl`.

### Task 4: Whole jobs and a backup

**Files:** Modify `crates/engine/src/testkit.rs`; modify and test `crates/engine/src/backup.rs`.

- [ ] **Step 1:** `Drop for Harness` looks at the data folder of a native run after `stop_native` and before the folder
  goes, and fails the test on a refusal unless it already panics.
- [ ] **Step 2:** `a_backup_put_back_by_hand_passes_the_look`, Windows only: a folder made by `protect_data_folder`, the
  files of a backup, `before_start`, Windows' own `tar -xf` in that folder, `look_at_data_folder` is `Ok(())`.
- [ ] **Step 3:** `an_app_folder_with_the_apps_files_passes_again` in `win/folder.rs`, over `APP_FILES`.
- [ ] **Step 4:** The check for Windows is clean for `lazymkv-engine` with its tests.

### Task 5: Documents, review, pull request, mini PC

- [ ] **Step 1:** The design's list of documents (part 8), and the design itself with R1.
- [ ] **Step 2:** A fresh reviewer (Opus) reads the branch against the design. Its findings are worked in.
- [ ] **Step 3:** Push, draft pull request, Windows CI. The two times of the look, new and old, go into the notes.
- [ ] **Step 4:** The listing on the mini PC: read only, counts only.
