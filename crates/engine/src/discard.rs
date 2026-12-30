//! The `discard_preview` request's worker (phase 3 design, parts 6.8, 11; ruling T32-R7): the bytes and file count of a
//! job's staging folder, counted on a thread of its own because it reads the staging share, which the owner thread
//! never reads. It only reads. Def: P3-T10. Use: P3-T15, P3-T16.

use std::fs;
use std::io::ErrorKind;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use lazymkv_core::settings::configured_root;
use lazymkv_platform::{Reach, ShareConnector};
use serde_json::{json, Value};

use crate::cleanup::keeps_replaced;
use crate::file_phase::REPLACED_FOLDER;
use crate::owner::panic_text;

/// The start of the `unknown` reason of a preview whose staging share did not answer (ruling T32-R7). Def: P3-T10.
/// Use: P3-T15, P3-T16.
pub(crate) const STAGING_UNANSWERED: &str = "the staging share did not answer: ";

/// Counts `<staging_root>/<id>/` on a thread of its own and hands the answer to `reply` (phase 3 design, part 6.8;
/// ruling T32-R7): `{"bytes": n, "files": n}`, the sum of the sizes of the regular files under the folder and their
/// count, no link followed and a `replaced` folder the discard keeps left out (Ruling T32-E11) and counted apart as
/// `kept_files` and `kept_bytes`, which are there only when such a folder is kept (Ruling T33-R10), and beside them
/// `aside_until_unix`, the second `aside_until` until which its files are kept, when it is given (RF-R13); zeros for a
/// job with no staging root set (`configured_root`) or with no folder there; `{"unknown": "<reason>"}` when the share
/// does not answer (`STAGING_UNANSWERED` and its reason) or a folder under it cannot be read (its path and the error),
/// which a client shows as a size it does not know. A panic is answered as `unknown` with its text. The owner thread
/// keeps the handle and does not wait for it at a stop. Def: P3-T10. Use: P3-T15, P3-T16. Changed: the review page's
/// answers, task 5.
pub(crate) fn spawn_preview(
    id: String,
    staging_root: Option<String>,
    aside_until: Option<u64>,
    shares: Arc<dyn ShareConnector>,
    reply: impl FnOnce(Value) + Send + 'static,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let answer = || preview(&id, staging_root.as_deref(), aside_until, shares.as_ref());
        let counted = panic::catch_unwind(AssertUnwindSafe(answer));
        reply(counted.unwrap_or_else(|payload| json!({ "unknown": panic_text(&*payload) })));
    })
}

/// The preview's answer for job `id` under `staging_root`, whose files moved aside are kept until `aside_until`.
fn preview(id: &str, staging_root: Option<&str>, aside_until: Option<u64>, shares: &dyn ShareConnector) -> Value {
    let Some(root) = configured_root(staging_root) else {
        return json!({"bytes": 0, "files": 0});
    };
    if let Reach::Unreachable(why) = shares.reach(root) {
        return json!({ "unknown": format!("{STAGING_UNANSWERED}{why}") });
    }
    match count(&Path::new(root).join(id)) {
        Ok(counted) => {
            let mut answer = json!({"bytes": counted.bytes, "files": counted.files});
            if let Some((files, bytes)) = counted.kept {
                answer["kept_files"] = json!(files);
                answer["kept_bytes"] = json!(bytes);
                if let Some(until) = aside_until {
                    answer["aside_until_unix"] = json!(until);
                }
            }
            answer
        }
        Err(reason) => json!({ "unknown": reason }),
    }
}

/// What `count` found under a job's staging folder.
struct Counted {
    bytes: u64,
    files: u64,
    /// The count and bytes of the regular files in the `replaced` folder a discard keeps; None when none is kept.
    kept: Option<(u64, u64)>,
}

/// The bytes and count of the regular files under `folder`, read by each entry's own type, so a link is neither
/// followed nor counted, and leaving out a `replaced` folder the discard keeps (`cleanup::keeps_replaced`; Ruling
/// T32-E11, rule 5; P3-T11 fix round 1), which is counted apart as `kept` (Ruling T33-R10); zeros and no `kept` when
/// `folder` is not there. Err is the path that could not be read and the error.
fn count(folder: &Path) -> Result<Counted, String> {
    match fs::symlink_metadata(folder) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => return Ok(Counted { bytes: 0, files: 0, kept: None }),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Counted { bytes: 0, files: 0, kept: None }),
        Err(error) => return Err(format!("{}: {error}", folder.display())),
    }
    // Ruling T32-E11, rule 5: a `replaced` folder the discard keeps is not counted with the rest.
    let kept = keeps_replaced(folder).then(|| folder.join(REPLACED_FOLDER));
    let (bytes, files) = walk(folder, kept.as_deref())?;
    let kept = match kept {
        Some(replaced) => {
            let (kept_bytes, kept_files) = walk(&replaced, None)?;
            Some((kept_files, kept_bytes))
        }
        None => None,
    };
    Ok(Counted { bytes, files, kept })
}

/// The bytes and count of the regular files under `start`, not entering the folder `skip`.
fn walk(start: &Path, skip: Option<&Path>) -> Result<(u64, u64), String> {
    let unread = |path: &Path, error: std::io::Error| format!("{}: {error}", path.display());
    let (mut bytes, mut files) = (0u64, 0u64);
    let mut folders: Vec<PathBuf> = vec![start.to_path_buf()];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(&next).map_err(|error| unread(&next, error))? {
            let entry = entry.map_err(|error| unread(&next, error))?;
            let path = entry.path();
            let kind = entry.file_type().map_err(|error| unread(&path, error))?;
            if kind.is_dir() && skip != Some(path.as_path()) {
                folders.push(path);
            } else if kind.is_file() {
                bytes += entry.metadata().map_err(|error| unread(&path, error))?.len();
                files += 1;
            }
        }
    }
    Ok((bytes, files))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lazymkv_core::testsupport::{Scratch, ScratchExt};
    use lazymkv_platform::fakes::FakeShares;

    /// Ruling T32-E11, rule 5: the preview does not count a non-empty `replaced` folder, which a discard keeps; the
    /// rest of the staging folder is counted as before.
    #[test]
    fn the_preview_does_not_count_the_replaced_folder_a_discard_keeps() {
        let s = Scratch::new("preview-replaced");
        s.write("staging/job-1/rip/t00/title_t00.mkv", "12345");
        s.write(&format!("staging/job-1/{REPLACED_FOLDER}/Film - 1080p.mkv"), "owner's film");
        let root = s.0.join("staging").display().to_string();
        let answer = preview("job-1", Some(&root), None, &FakeShares::new());
        assert_eq!((&answer["bytes"], &answer["files"]), (&json!(5), &json!(1)));
    }

    /// Ruling T33-R10: the kept `replaced` folder is counted apart, as `kept_files` and `kept_bytes`, and a job with no
    /// such folder has neither key.
    #[test]
    fn the_preview_counts_the_kept_replaced_folder_apart() {
        let s = Scratch::new("preview-kept");
        s.write("staging/job-1/rip/t00/title_t00.mkv", "12345");
        s.write(&format!("staging/job-1/{REPLACED_FOLDER}/Film - 1080p.mkv"), "owner's film");
        s.write("staging/job-2/rip/t00/title_t00.mkv", "12345");
        let root = s.0.join("staging").display().to_string();
        assert_eq!(
            preview("job-1", Some(&root), None, &FakeShares::new()),
            json!({"bytes": 5, "files": 1, "kept_bytes": 12, "kept_files": 1})
        );
        assert_eq!(preview("job-2", Some(&root), None, &FakeShares::new()), json!({"bytes": 5, "files": 1}));
        // An empty `replaced` folder is not kept, so it has no keys either.
        s.write("staging/job-3/rip/t00/title_t00.mkv", "12345");
        fs::create_dir_all(s.0.join(format!("staging/job-3/{REPLACED_FOLDER}"))).unwrap();
        assert_eq!(preview("job-3", Some(&root), None, &FakeShares::new()), json!({"bytes": 5, "files": 1}));
    }

    /// RF-R13: until when the kept library files are kept stands beside their count, and nowhere else.
    #[test]
    fn the_preview_says_until_when_files_are_kept() {
        let s = Scratch::new("preview-until");
        s.write("staging/job-1/rip/t00/title_t00.mkv", "12345");
        s.write(&format!("staging/job-1/{REPLACED_FOLDER}/Film - 1080p.mkv"), "owner's film");
        s.write("staging/job-2/rip/t00/title_t00.mkv", "12345");
        let root = s.0.join("staging").display().to_string();
        let day = Some(1_800_604_800);
        assert_eq!(
            preview("job-1", Some(&root), day, &FakeShares::new()),
            json!({"bytes": 5, "files": 1, "kept_bytes": 12, "kept_files": 1, "aside_until_unix": 1_800_604_800})
        );
        assert_eq!(preview("job-2", Some(&root), day, &FakeShares::new()), json!({"bytes": 5, "files": 1}));
        assert_eq!(preview("job-3", Some(&root), day, &FakeShares::new()), json!({"bytes": 0, "files": 0}));
    }
}
