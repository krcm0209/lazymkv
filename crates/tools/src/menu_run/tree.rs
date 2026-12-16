//! The disc tree a session plays (agent mode step 4, pull request 2, Task 1; ST-18 for the stand-ins): the files a
//! job keeps (`nav/` and `menu-files/`) copied to their places, and for every video clip the listing names an empty
//! sparse stand-in of its listed size, so a player finds a clip of the right length that takes no space. The tree is
//! made whole in a part folder and put in place by one rename, or not at all. No error text holds a name from a disc.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use lazymkv_core::recording::files::FilesEntry;
use lazymkv_core::snapshot::menu_file_name_refused;
use lazymkv_platform::{make_sparse_file, read_plain};

use super::runtime::sha256_hex;

/// The most bytes of `files.json` that are read: 64 MiB.
const LISTING_MAX_BYTES: u64 = 64 * 1024 * 1024;
/// What is appended to the target's name to make the part folder's (PF-4).
pub(crate) const PART_SUFFIX: &str = ".lazymkv-new";
/// The folders of a job whose files are copied.
const KEPT_FOLDERS: [&str; 2] = ["nav", "menu-files"];
/// A listing path under this folder, ASCII letters folded, is a clip.
const CLIP_FOLDER: &str = "BDMV/STREAM/";

/// What `make_tree` made: the files copied and their bytes, the stand-ins and their listed bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TreeReport {
    /// How many kept files were copied.
    pub copied: usize,
    /// The bytes of the copied files.
    pub copied_bytes: u64,
    /// How many stand-ins were made.
    pub stand_ins: usize,
    /// The listed bytes of the stand-ins (their length, not the space they take).
    pub stand_in_bytes: u64,
}

/// A relative path with `/` between its parts, joined part by part under `base` (so it is right on Windows too).
fn under(base: &Path, relative: &str) -> PathBuf {
    relative.split('/').fold(base.to_path_buf(), |path, part| path.join(part))
}

/// True when nothing, not even a broken link, is at `path`.
fn absent(path: &Path) -> bool {
    fs::symlink_metadata(path).is_err()
}

/// `<job_dir>/files.json` as a listing of (path, size) pairs. Err is a fixed sentence.
fn read_listing(job_dir: &Path) -> Result<Vec<(String, u64)>, String> {
    let bytes = read_plain(&job_dir.join("files.json"), LISTING_MAX_BYTES)
        .map_err(|error| format!("files.json: {}", error_words(&error)))?;
    let entries: Vec<FilesEntry> =
        serde_json::from_slice(&bytes).map_err(|_| "files.json is not a listing".to_string())?;
    entries
        .into_iter()
        .map(|entry| match u64::try_from(entry.size) {
            Ok(size) => Ok((entry.path, size)),
            Err(_) => Err("files.json holds a negative size".to_string()),
        })
        .collect()
}

/// The listing signature of a job's `files.json` (SC-12): one line `path|size` per file, the path as the listing
/// spells it, the lines sorted by their bytes, each ended by one line feed, and the SHA-256 of those bytes as
/// lower-case hex. Err is `make_tree`'s sentence for a listing that does not read.
pub fn listing_sig(job_dir: &Path) -> Result<String, String> {
    let listing = read_listing(job_dir)?;
    let mut lines: Vec<String> = listing.into_iter().map(|(path, size)| format!("{path}|{size}\n")).collect();
    lines.sort();
    Ok(sha256_hex(lines.concat().as_bytes()))
}

/// The words of an io error, without a path: the fixed text of a `read_plain` refusal, or the error's kind.
fn error_words(error: &io::Error) -> String {
    if error.kind() == io::ErrorKind::InvalidInput {
        error.to_string()
    } else {
        error.kind().to_string()
    }
}

/// True when `path` is a real folder, not a link to one.
fn real_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).map(|meta| meta.file_type().is_dir()).unwrap_or(false)
}

/// Every plain file below `folder` as (relative path with `/`, where it is), sorted by path. A link or anything that
/// is neither a plain file nor a folder is an error.
fn plain_files(folder: &Path, label: &str) -> Result<Vec<(String, PathBuf)>, String> {
    let mut found = Vec::new();
    collect(folder, "", label, &mut found)?;
    found.sort();
    Ok(found)
}

fn collect(folder: &Path, prefix: &str, label: &str, found: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
    let unreadable = |error: io::Error| format!("{label} cannot be read: {}", error_words(&error));
    for entry in fs::read_dir(folder).map_err(unreadable)? {
        let entry = entry.map_err(unreadable)?;
        let name = entry.file_name().into_string().map_err(|_| format!("{label} holds a name that is not text"))?;
        let kind = fs::symlink_metadata(entry.path()).map_err(unreadable)?.file_type();
        let relative = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
        if kind.is_file() {
            found.push((relative, entry.path()));
        } else if kind.is_dir() {
            collect(&entry.path(), &relative, label, found)?;
        } else {
            return Err(format!("{label} holds a link or a file that is not plain"));
        }
    }
    Ok(())
}

/// Copies `from` to the new file `to`, whole. Returns the bytes copied.
fn copy_new(from: &Path, to: &Path) -> io::Result<u64> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut input = fs::File::open(from)?;
    let mut output = fs::OpenOptions::new().write(true).create_new(true).open(to)?;
    let copied = io::copy(&mut input, &mut output)?;
    output.sync_all()?;
    Ok(copied)
}

/// Makes the playable disc tree `out` from the job folder `job_dir`. It reads `files.json` (through
/// `read_plain`, at most 64 MiB), `nav/` and `menu-files/`, each a real folder; `out` and `out` with `.lazymkv-new`
/// appended must not exist and `out`'s parent must. The tree is built in the second and put in place by one rename
/// that never replaces; any failure removes what was built and leaves `out` absent. Every plain file below `nav/` and
/// `menu-files/` is copied to the same relative path; a link, anything neither a plain file nor a folder, or a path in
/// both folders refuses the tree. Every listing entry whose path, ASCII letters folded, begins with `BDMV/STREAM/`
/// gets an empty sparse stand-in of the listed size at the listing's spelling; its name must pass the name rule of a
/// kept file and must not be a copied file; a listing with no such entry is refused (`the listing names no clip`).
/// An Err is a fixed sentence that names no file of the disc.
pub fn make_tree(job_dir: &Path, out: &Path) -> Result<TreeReport, String> {
    let name = out.file_name().ok_or_else(|| "the target has no name".to_string())?;
    let parent = match out.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let mut part_name = name.to_os_string();
    part_name.push(PART_SUFFIX);
    let part = parent.join(part_name);
    if !absent(out) {
        return Err("the target exists".to_string());
    }
    if !absent(&part) {
        return Err("the part folder exists".to_string());
    }
    // The parent may be reached through a link; `out` and the part folder are never links.
    if !fs::metadata(parent).map(|meta| meta.is_dir()).unwrap_or(false) {
        return Err("the target's parent folder does not exist".to_string());
    }
    let listing = read_listing(job_dir)?;
    let mut copies: Vec<(String, PathBuf)> = Vec::new();
    for folder in KEPT_FOLDERS {
        let path = job_dir.join(folder);
        if !real_folder(&path) {
            return Err(format!("{folder} is not a folder"));
        }
        copies.extend(plain_files(&path, folder)?);
    }
    let mut seen = BTreeSet::new();
    if !copies.iter().all(|(relative, _)| seen.insert(relative.clone())) {
        return Err("a file is in both nav and menu-files".to_string());
    }
    let folded: BTreeSet<String> = copies.iter().map(|(relative, _)| relative.to_ascii_uppercase()).collect();
    let clips: Vec<&(String, u64)> =
        listing.iter().filter(|(path, _)| path.to_ascii_uppercase().starts_with(CLIP_FOLDER)).collect();
    if clips.is_empty() {
        return Err("the listing names no clip".to_string());
    }
    for (path, _) in &clips {
        if menu_file_name_refused(path) {
            return Err("a listed clip has a name the tree does not take".to_string());
        }
        if folded.contains(&path.to_ascii_uppercase()) {
            return Err("a listed clip is also a kept file".to_string());
        }
    }
    fs::create_dir(&part).map_err(|error| format!("the part folder cannot be made: {}", error_words(&error)))?;
    let built = build(&part, &copies, &clips);
    let placed = built.and_then(|report| put_in_place(&part, out).map(|()| report));
    match placed {
        Err(reason) if fs::remove_dir_all(&part).is_err() => {
            Err(format!("{reason}, and the part folder could not be removed"))
        }
        other => other,
    }
}

/// Copies the kept files into `part`, then makes the stand-ins.
fn build(part: &Path, copies: &[(String, PathBuf)], clips: &[&(String, u64)]) -> Result<TreeReport, String> {
    let mut report = TreeReport { copied: 0, copied_bytes: 0, stand_ins: 0, stand_in_bytes: 0 };
    for (relative, source) in copies {
        let bytes = copy_new(source, &under(part, relative))
            .map_err(|error| format!("a kept file cannot be copied: {}", error_words(&error)))?;
        report.copied += 1;
        report.copied_bytes = report.copied_bytes.saturating_add(bytes);
    }
    for (path, size) in clips {
        let made = made_stand_in(&under(part, path), *size);
        made.map_err(|error| format!("a stand-in cannot be made: {}", error_words(&error)))?;
        report.stand_ins += 1;
        report.stand_in_bytes = report.stand_in_bytes.saturating_add(*size);
    }
    Ok(report)
}

/// One stand-in: its folders, then the sparse file.
fn made_stand_in(at: &Path, size: u64) -> io::Result<()> {
    if let Some(parent) = at.parent() {
        fs::create_dir_all(parent)?;
    }
    make_sparse_file(at, size)
}

/// Puts the finished part folder at `out` without replacing anything. Windows moves a folder with
/// `rename_no_replace`; elsewhere that function links, which a folder refuses, so the folder is renamed with
/// `fs::rename` after `make_tree` found `out` absent (ruling T1-1). If something appears at `out` in between, an empty
/// folder is replaced, and a non-empty folder or a file refuses the move (the part folder is then removed).
fn put_in_place(part: &Path, out: &Path) -> Result<(), String> {
    #[cfg(windows)]
    let moved = lazymkv_platform::rename_no_replace(part, out);
    #[cfg(not(windows))]
    let moved = fs::rename(part, out);
    moved.map_err(|error| format!("the tree cannot be put in place: {}", error_words(&error)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::link_file;
    use lazymkv_core::testsupport::{Scratch, ScratchExt};

    const CLIP_ONE: u64 = 3_000_000_000;

    /// A made-up job folder under `scratch`: three kept files and a listing that also names two clips.
    fn job(scratch: &Scratch) -> PathBuf {
        scratch.write("job/nav/BDMV/index.bdmv", "i");
        scratch.write("job/nav/BDMV/PLAYLIST/00001.mpls", "p");
        scratch.write("job/menu-files/BDMV/JAR/00000.jar", "j");
        list(scratch, &[("BDMV/index.bdmv", 1), ("BDMV/PLAYLIST/00001.mpls", 1), ("BDMV/JAR/00000.jar", 1)], &[
            ("BDMV/STREAM/00001.m2ts", CLIP_ONE as i64),
            ("BDMV/STREAM/00002.m2ts", 0),
        ]);
        scratch.0.join("job")
    }

    /// Writes `job/files.json` from the kept files and the clips.
    fn list(scratch: &Scratch, kept: &[(&str, i64)], clips: &[(&str, i64)]) {
        let entries: Vec<serde_json::Value> = kept
            .iter()
            .chain(clips)
            .map(|(path, size)| serde_json::json!({ "path": path, "size": size }))
            .collect();
        scratch.write("job/files.json", serde_json::to_vec_pretty(&entries).unwrap());
    }

    #[test]
    fn listing_sig_is_the_sha256_of_the_sorted_path_size_lines() {
        use sha2::{Digest, Sha256};
        let scratch = Scratch::new("tree-sig");
        let write = |text: &str| scratch.write("job/files.json", text);
        write(r#"[{"path":"BDMV/index.bdmv","size":280},{"path":"BDMV/BDJO/00000.bdjo","size":1024}]"#);
        let digest = Sha256::digest(b"BDMV/BDJO/00000.bdjo|1024\nBDMV/index.bdmv|280\n");
        let expected: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(listing_sig(&scratch.0.join("job")), Ok(expected.clone()));
        write(r#"[{"path":"BDMV/BDJO/00000.bdjo","size":1024},{"path":"BDMV/index.bdmv","size":280}]"#);
        assert_eq!(listing_sig(&scratch.0.join("job")), Ok(expected));
        write("not json");
        assert_eq!(listing_sig(&scratch.0.join("job")), Err("files.json is not a listing".to_string()));
    }

    fn out_of(scratch: &Scratch) -> PathBuf {
        scratch.0.join("tree")
    }

    fn part_of(scratch: &Scratch) -> PathBuf {
        scratch.0.join("tree.lazymkv-new")
    }

    fn only_job_is_left(scratch: &Scratch) {
        assert!(!out_of(scratch).exists() && !part_of(scratch).exists(), "something was left");
    }

    #[test]
    fn the_tree_holds_the_kept_files_and_a_stand_in_for_every_clip() {
        let scratch = Scratch::new("tree-ok");
        let job = job(&scratch);
        let out = out_of(&scratch);
        let report = make_tree(&job, &out).unwrap();
        assert_eq!((report.copied, report.stand_ins, report.stand_in_bytes), (3, 2, CLIP_ONE));
        assert_eq!(report.copied_bytes, 3);
        assert_eq!(fs::read(out.join("BDMV/JAR/00000.jar")).unwrap(), b"j");
        assert_eq!(fs::read(out.join("BDMV/index.bdmv")).unwrap(), b"i");
        assert_eq!(fs::metadata(out.join("BDMV/STREAM/00001.m2ts")).unwrap().len(), CLIP_ONE);
        assert_eq!(fs::metadata(out.join("BDMV/STREAM/00002.m2ts")).unwrap().len(), 0);
        assert!(!part_of(&scratch).exists());
    }

    #[test]
    fn a_stand_in_takes_no_space() {
        let scratch = Scratch::new("tree-sparse");
        let job = job(&scratch);
        let out = out_of(&scratch);
        make_tree(&job, &out).unwrap();
        let clip = fs::metadata(out.join("BDMV/STREAM/00001.m2ts")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert!(clip.blocks() * 512 < 1024 * 1024, "{} blocks", clip.blocks());
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            const SPARSE: u32 = 0x200;
            assert_ne!(clip.file_attributes() & SPARSE, 0, "the sparse attribute is not set");
        }
    }

    #[test]
    fn an_existing_target_is_refused_and_left_alone() {
        let scratch = Scratch::new("tree-taken");
        let job = job(&scratch);
        let out = out_of(&scratch);
        scratch.write("tree/keep.txt", "mine");
        assert!(make_tree(&job, &out).is_err());
        assert_eq!(fs::read(out.join("keep.txt")).unwrap(), b"mine");
        assert!(!part_of(&scratch).exists());
        fs::remove_dir_all(&out).unwrap();
        scratch.write("tree.lazymkv-new/old.txt", "theirs");
        assert!(make_tree(&job, &out).is_err());
        assert_eq!(fs::read(part_of(&scratch).join("old.txt")).unwrap(), b"theirs");
        assert!(!out.exists());
    }

    #[test]
    fn a_tree_is_made_in_a_folder_reached_through_a_linked_parent() {
        let scratch = Scratch::new("tree-linked-parent");
        let job = job(&scratch);
        scratch.write("real/keep.txt", "x");
        if !crate::testutil::link_dir(&scratch.0.join("real"), &scratch.0.join("alias")) {
            return;
        }
        let report = make_tree(&job, &scratch.0.join("alias").join("tree")).unwrap();
        assert_eq!(report.copied, 3);
        assert!(scratch.0.join("real/tree/BDMV/JAR/00000.jar").is_file());
    }

    #[test]
    fn a_missing_parent_folder_is_refused() {
        let scratch = Scratch::new("tree-parent");
        let job = job(&scratch);
        let out = scratch.0.join("nowhere").join("tree");
        assert!(make_tree(&job, &out).is_err());
        assert!(!scratch.0.join("nowhere").exists());
    }

    #[test]
    fn a_link_among_the_kept_files_refuses_the_tree() {
        let scratch = Scratch::new("tree-link");
        let job = job(&scratch);
        scratch.write("elsewhere.txt", "x");
        if !link_file(&scratch.0.join("elsewhere.txt"), &job.join("menu-files/BDMV/JAR/link.jar")) {
            return;
        }
        assert!(make_tree(&job, &out_of(&scratch)).is_err());
        only_job_is_left(&scratch);
    }

    #[test]
    fn a_listing_name_that_climbs_out_is_refused() {
        let scratch = Scratch::new("tree-climb");
        let job = job(&scratch);
        list(&scratch, &[("BDMV/index.bdmv", 1)], &[("BDMV/STREAM/../../x.m2ts", 5), ("BDMV/STREAM/00001.m2ts", 5)]);
        assert!(make_tree(&job, &out_of(&scratch)).is_err());
        only_job_is_left(&scratch);
        assert!(!scratch.0.join("x.m2ts").exists());
    }

    #[test]
    fn a_clip_spelled_in_another_case_gets_its_stand_in() {
        let scratch = Scratch::new("tree-case");
        let job = job(&scratch);
        list(&scratch, &[("BDMV/index.bdmv", 1)], &[("bdmv/stream/00003.M2TS", 7)]);
        let report = make_tree(&job, &out_of(&scratch)).unwrap();
        assert_eq!((report.stand_ins, report.stand_in_bytes), (1, 7));
        assert_eq!(fs::metadata(out_of(&scratch).join("bdmv/stream/00003.M2TS")).unwrap().len(), 7);
    }

    #[test]
    fn a_listing_without_a_clip_is_refused() {
        let scratch = Scratch::new("tree-noclip");
        let job = job(&scratch);
        list(&scratch, &[("BDMV/index.bdmv", 1)], &[]);
        assert_eq!(make_tree(&job, &out_of(&scratch)), Err("the listing names no clip".to_string()));
        only_job_is_left(&scratch);
    }

    #[test]
    fn a_file_in_both_folders_is_refused() {
        let scratch = Scratch::new("tree-both");
        let job = job(&scratch);
        scratch.write("job/nav/BDMV/JAR/00000.jar", "again");
        assert!(make_tree(&job, &out_of(&scratch)).is_err());
        only_job_is_left(&scratch);
    }

    #[test]
    fn a_clip_that_is_also_a_kept_file_is_refused() {
        let scratch = Scratch::new("tree-clash");
        let job = job(&scratch);
        scratch.write("job/menu-files/BDMV/STREAM/00001.m2ts", "real");
        assert!(make_tree(&job, &out_of(&scratch)).is_err());
        only_job_is_left(&scratch);
    }

    #[test]
    fn a_job_without_its_folders_or_listing_is_refused() {
        let scratch = Scratch::new("tree-job");
        for missing in ["files.json", "nav", "menu-files"] {
            let job = job(&scratch);
            let path = job.join(missing);
            if path.is_dir() {
                fs::remove_dir_all(&path).unwrap();
            } else {
                fs::remove_file(&path).unwrap();
            }
            assert!(make_tree(&job, &out_of(&scratch)).is_err(), "{missing}");
            only_job_is_left(&scratch);
            fs::remove_dir_all(&job).unwrap();
        }
    }

    #[test]
    fn a_listing_with_a_negative_size_is_refused() {
        let scratch = Scratch::new("tree-negative");
        let job = job(&scratch);
        list(&scratch, &[("BDMV/index.bdmv", 1)], &[("BDMV/STREAM/00001.m2ts", -1)]);
        assert!(make_tree(&job, &out_of(&scratch)).is_err());
        only_job_is_left(&scratch);
    }

    #[test]
    fn the_refusals_name_no_file_of_the_disc() {
        let scratch = Scratch::new("tree-words");
        let job = job(&scratch);
        scratch.write("job/nav/BDMV/JAR/00000.jar", "again");
        let reason = make_tree(&job, &out_of(&scratch)).unwrap_err();
        assert!(!reason.contains("00000"), "{reason}");
    }
}
