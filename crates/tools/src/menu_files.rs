//! The copy of a Java menu's files into a job folder, whole or not at all (plan: agent mode step 3, KF-6 to KF-9).

use lazymkv_core::fingerprint::DiscFile;
use lazymkv_core::snapshot::{menu_files_plan, MenuFilesPlan};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// The folder a finished copy lives in, inside the job folder (KF-6).
pub const MENU_FILES_DIR: &str = "menu-files";
/// The folder the copy is made in; it becomes `MENU_FILES_DIR` by one rename after every file is done (KF-6).
pub const MENU_FILES_NEW: &str = "menu-files.lazymkv-new";

/// The copy reads and asks to stop in pieces of this many bytes (KF-8).
const CHUNK: usize = 1024 * 1024;

/// Why a copy was asked to stop (KF-8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Cancelled,
    OutOfTime,
}

/// How a call of `keep_menu_files` ended (KF-6 to KF-9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuFilesKept {
    /// `menu-files` was already in the job folder; nothing was touched.
    AlreadyKept,
    /// The disc has no Java menu; nothing was made.
    NoJavaMenu,
    /// The folder was made whole: this many files, this many bytes.
    Kept { files: usize, bytes: u64 },
    /// The menu files are over a cap; nothing was made.
    OverCap { files: usize, bytes: u64 },
    /// The copy failed; nothing was left behind.
    Failed { reason: String },
    /// The copy was stopped; nothing was left behind.
    Stopped(Stop),
}

/// The size in MiB with one decimal, for example `13.0 MiB`.
pub fn size_text(bytes: u64) -> String {
    format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
}

/// Copy the menu files of the disc at `root` (listed in `files`) into `<job_dir>/menu-files`, whole or not at all
/// (KF-6 to KF-9). First a leftover `<job_dir>/menu-files.lazymkv-new` of any kind is removed; only then is
/// `<job_dir>/menu-files` looked at: a folder is `AlreadyKept`, anything else `Failed`, and absent goes on (KF-9,
/// KF-E3: so a leftover goes even beside a kept folder). A leftover that could not be removed is `Failed` naming it,
/// unless `menu-files` is a folder: then the answer is still `AlreadyKept` and the leftover stays for the next call
/// (KF-E5). Every file is made new in
/// `<job_dir>/menu-files.lazymkv-new`, read no further than one byte past its listed size, compared with that size and
/// flushed; the folder is then renamed (KF-E7: on Windows the rename is tried again every 100 ms while the system
/// holds the folder, at most 50 tries; elsewhere once). `should_stop` is asked before each file and after each 1 MiB.
/// Never panics on an I/O error and never returns one: every failure is `Failed` with the temporary folder removed.
pub fn keep_menu_files(
    root: &Path,
    files: &[DiscFile],
    job_dir: &Path,
    max_bytes: u64,
    max_files: usize,
    should_stop: &dyn Fn() -> Option<Stop>,
) -> MenuFilesKept {
    // KF-E3: the leftover goes before the kept folder is looked at, so it goes beside a kept folder too. KF-E5: a
    // removal that fails is remembered, and is the answer only when no kept folder is there.
    let temp = job_dir.join(MENU_FILES_NEW);
    let leftover = match fs::symlink_metadata(&temp) {
        Ok(meta) => if meta.is_dir() { fs::remove_dir_all(&temp) } else { fs::remove_file(&temp) },
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    };
    let kept = job_dir.join(MENU_FILES_DIR);
    match fs::symlink_metadata(&kept) {
        Ok(meta) if meta.is_dir() => return MenuFilesKept::AlreadyKept,
        _ if leftover.is_err() => {}
        Ok(_) => return failed("menu-files is not a folder".to_string()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return failed(format!("{MENU_FILES_DIR}: {error}")),
    }
    if let Err(error) = leftover {
        return failed(format!("{MENU_FILES_NEW}: {error}"));
    }
    let (planned, bytes) = match menu_files_plan(files, max_bytes, max_files) {
        MenuFilesPlan::NoJavaMenu => return MenuFilesKept::NoJavaMenu,
        MenuFilesPlan::OverCap { files, bytes } => return MenuFilesKept::OverCap { files, bytes },
        // KF-E8: the debug form (quotes, control characters escaped) so a disc's name cannot forge a log line.
        MenuFilesPlan::Refused { path } => return failed(format!("a file name the job does not copy: {path:?}")),
        MenuFilesPlan::Keep { files, bytes } => (files, bytes),
    };
    // `create_dir`, not `create_dir_all`: a job folder that is gone is never made again by the copy.
    if let Err(error) = fs::create_dir(&temp) {
        return failed(format!("{MENU_FILES_NEW}: {error}"));
    }
    // Every file handle is closed inside `copy_one`, so the rename below is safe on Windows.
    // KF-E7: where the system holds a folder that has just-written files (Windows), the rename is tried again.
    let outcome = copy_all(root, &planned, &temp, should_stop).and_then(|()| {
        rename_retrying(&mut || fs::rename(&temp, &kept), &is_held, RENAME_PAUSE, should_stop)
    });
    match outcome {
        Ok(()) => MenuFilesKept::Kept { files: planned.len(), bytes },
        Err(why) => {
            let _ = fs::remove_dir_all(&temp);
            match why {
                Interrupted::Failed(reason) => failed(reason),
                Interrupted::Stopped(stop) => MenuFilesKept::Stopped(stop),
            }
        }
    }
}

/// KF-E7: the final rename is tried at most this many times in all (with `RENAME_PAUSE` between, about 5 s).
const RENAME_TRIES: u32 = 50;
/// KF-E7: the pause between two tries of the final rename.
const RENAME_PAUSE: std::time::Duration = std::time::Duration::from_millis(100);

/// Run `operation` (the final rename); while it fails with an error `is_held` calls held, wait `pause` and try
/// again, at most `RENAME_TRIES` tries in all, asking `should_stop` before each further try (KF-E7).
fn rename_retrying(
    operation: &mut dyn FnMut() -> io::Result<()>,
    is_held: &dyn Fn(&io::Error) -> bool,
    pause: std::time::Duration,
    should_stop: &dyn Fn() -> Option<Stop>,
) -> Result<(), Interrupted> {
    let mut tries = 1;
    loop {
        let error = match operation() {
            Ok(()) => return Ok(()),
            Err(error) => error,
        };
        if tries >= RENAME_TRIES || !is_held(&error) {
            return Err(Interrupted::Failed(format!("{MENU_FILES_DIR}: {error}")));
        }
        if let Some(stop) = should_stop() {
            return Err(Interrupted::Stopped(stop));
        }
        std::thread::sleep(pause);
        tries += 1;
    }
}

/// KF-E7: on Windows a folder cannot be renamed or deleted while a file under it is open (a virus scanner opens
/// just-written files), which shows as os error 5, 32 or 33. On other systems nothing is held, so here the rename is
/// tried once. The rebuild of a session's folder asks the same test (`menu_run/rebuild.rs`).
pub(crate) fn is_held(error: &io::Error) -> bool {
    cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33))
}

fn failed(reason: String) -> MenuFilesKept {
    MenuFilesKept::Failed { reason }
}

enum Interrupted {
    Failed(String),
    Stopped(Stop),
}

fn copy_all(
    root: &Path,
    planned: &[DiscFile],
    temp: &Path,
    should_stop: &dyn Fn() -> Option<Stop>,
) -> Result<(), Interrupted> {
    for file in planned {
        if let Some(stop) = should_stop() {
            return Err(Interrupted::Stopped(stop));
        }
        copy_one(root, file, temp, should_stop)?;
    }
    Ok(())
}

/// A relative path with `/` between its parts, joined part by part under `base` (so it is right on Windows too).
fn under(base: &Path, relative: &str) -> PathBuf {
    relative.split('/').fold(base.to_path_buf(), |path, part| path.join(part))
}

fn copy_one(
    root: &Path,
    file: &DiscFile,
    temp: &Path,
    should_stop: &dyn Fn() -> Option<Stop>,
) -> Result<(), Interrupted> {
    let io_error = |error: io::Error| Interrupted::Failed(format!("{}: {error}", file.path));
    let source = under(root, &file.path);
    let destination = under(temp, &file.path);
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(io_error)?;
    }
    let mut input = fs::File::open(&source).map_err(io_error)?;
    let mut output = fs::OpenOptions::new().write(true).create_new(true).open(&destination).map_err(io_error)?;
    copy_bytes(&mut input, &mut output, file, should_stop)?;
    output.sync_all().map_err(io_error)?;
    Ok(())
}

/// Copy `input` to `output` in chunks, asking `should_stop` after each. Never reads more than one byte past the
/// listed size, so a longer file is caught without being read to its end; a shorter one is caught at its end.
fn copy_bytes(
    input: &mut impl Read,
    output: &mut impl Write,
    file: &DiscFile,
    should_stop: &dyn Fn() -> Option<Stop>,
) -> Result<(), Interrupted> {
    let io_error = |error: io::Error| Interrupted::Failed(format!("{}: {error}", file.path));
    let mut buffer = vec![0u8; CHUNK];
    let mut copied: u64 = 0;
    loop {
        let room = file.size.saturating_sub(copied).saturating_add(1);
        let want = usize::try_from(room).unwrap_or(CHUNK).min(CHUNK);
        let got = input.read(&mut buffer[..want]).map_err(io_error)?;
        if got == 0 {
            break;
        }
        copied += got as u64;
        if copied > file.size {
            return Err(Interrupted::Failed(format!(
                "{} is longer than the {} bytes the disc listed",
                file.path, file.size
            )));
        }
        output.write_all(&buffer[..got]).map_err(io_error)?;
        if let Some(stop) = should_stop() {
            return Err(Interrupted::Stopped(stop));
        }
    }
    if copied != file.size {
        return Err(Interrupted::Failed(format!("{} is {copied} bytes, the disc listed {}", file.path, file.size)));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::list_files;
    use crate::testutil::temp_dir;
    use std::cell::Cell;

    const CAP_BYTES: u64 = lazymkv_core::snapshot::MENU_FILES_MAX_BYTES;
    const CAP_FILES: usize = lazymkv_core::snapshot::MENU_FILES_MAX_FILES;
    const JAR: &str = "BDMV/JAR/00000.jar";

    fn write(root: &Path, rel: &str, bytes: &[u8]) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn never() -> Option<Stop> {
        None
    }

    fn disc(tag: &str) -> PathBuf {
        let root = temp_dir(tag);
        write(&root, "BDMV/BDJO/00000.bdjo", b"bdjo bytes");
        write(&root, JAR, b"jar bytes jar bytes");
        write(&root, "BDMV/JAR/00000/a.png", b"png");
        write(&root, "BDMV/CLIPINF/00001.clpi", b"clpi");
        write(&root, "CERTIFICATE/id.bdmv", b"cert");
        write(&root, "BDMV/STREAM/00001.m2ts", &[7u8; 100]);
        write(&root, "AACS/Unit_Key_RO.inf", b"key");
        write(&root, "BDMV/index.bdmv", b"index");
        root
    }

    fn listing(root: &Path) -> Vec<DiscFile> {
        list_files(root).unwrap()
    }

    fn run(root: &Path, files: &[DiscFile], job: &Path) -> MenuFilesKept {
        keep_menu_files(root, files, job, CAP_BYTES, CAP_FILES, &never)
    }

    fn neither_folder(job: &Path) -> bool {
        !job.join(MENU_FILES_DIR).exists() && !job.join(MENU_FILES_NEW).exists()
    }

    fn all_files(dir: &Path) -> Vec<String> {
        fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(base, &path, out);
                } else {
                    out.push(path.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"));
                }
            }
        }
        let mut out = Vec::new();
        walk(dir, dir, &mut out);
        out.sort();
        out
    }

    #[test]
    fn the_menu_files_are_kept_whole_at_their_paths_and_nothing_else_is() {
        let (root, job) = (disc("kd"), temp_dir("kj"));
        let files = listing(&root);
        let paths = [
            "BDMV/BDJO/00000.bdjo",
            "BDMV/CLIPINF/00001.clpi",
            JAR,
            "BDMV/JAR/00000/a.png",
            "CERTIFICATE/id.bdmv",
        ];
        let sum: u64 = files.iter().filter(|f| paths.contains(&f.path.as_str())).map(|f| f.size).sum();

        assert_eq!(run(&root, &files, &job), MenuFilesKept::Kept { files: 5, bytes: sum });

        let kept = job.join(MENU_FILES_DIR);
        for path in paths {
            assert_eq!(fs::read(under(&kept, path)).unwrap(), fs::read(under(&root, path)).unwrap(), "{path}");
        }
        let mut expected: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
        expected.sort();
        assert_eq!(all_files(&kept), expected);
        assert!(!job.join(MENU_FILES_NEW).exists());
    }

    #[test]
    fn a_disc_without_a_java_menu_leaves_the_job_folder_untouched() {
        let (root, job) = (temp_dir("nd"), temp_dir("nj"));
        write(&root, "BDMV/index.bdmv", b"index");
        write(&root, "BDMV/STREAM/00001.m2ts", &[0u8; 10]);
        assert_eq!(run(&root, &listing(&root), &job), MenuFilesKept::NoJavaMenu);
        assert_eq!(fs::read_dir(&job).unwrap().count(), 0);
    }

    /// KF-7: the caps are the plan's 512 MiB and 4,096 files; the test below uses a small cap instead of a big file.
    #[test]
    fn the_caps_are_the_ones_the_plan_names() {
        assert_eq!(CAP_BYTES, 512 * 1024 * 1024);
        assert_eq!(CAP_FILES, 4096);
    }

    #[test]
    fn over_the_cap_nothing_is_copied() {
        let (root, job) = (disc("od"), temp_dir("oj"));
        let files = listing(&root);
        let expected_bytes: u64 =
            files.iter().filter(|f| lazymkv_core::snapshot::is_menu_file(&f.path)).map(|f| f.size).sum();
        // A small cap one byte under the menu files' total, so the real files are over it.
        let kept = keep_menu_files(&root, &files, &job, expected_bytes - 1, CAP_FILES, &never);
        assert_eq!(kept, MenuFilesKept::OverCap { files: 5, bytes: expected_bytes });
        assert!(neither_folder(&job));
    }

    #[test]
    fn a_folder_already_kept_is_left_as_it_is() {
        let (root, job) = (disc("ad"), temp_dir("aj"));
        write(&job, "menu-files/marker", b"m");
        assert_eq!(run(&root, &listing(&root), &job), MenuFilesKept::AlreadyKept);
        assert_eq!(all_files(&job.join(MENU_FILES_DIR)), vec!["marker".to_string()]);
        assert!(!job.join(MENU_FILES_NEW).exists());
    }

    #[test]
    fn a_leftover_beside_a_kept_folder_is_removed_and_the_kept_folder_is_left() {
        let (root, job) = (disc("lkd"), temp_dir("lkj"));
        write(&job, "menu-files/marker", b"m");
        write(&job, "menu-files.lazymkv-new/stale", b"s");
        assert_eq!(run(&root, &listing(&root), &job), MenuFilesKept::AlreadyKept);
        assert_eq!(all_files(&job.join(MENU_FILES_DIR)), vec!["marker".to_string()]);
        assert!(!job.join(MENU_FILES_NEW).exists());
    }

    /// KF-E5: a leftover that cannot be emptied (a file in a folder of mode 0o555) keeps the kept folder's answer.
    #[cfg(unix)]
    #[test]
    fn a_leftover_that_cannot_be_removed_does_not_hide_a_kept_folder() {
        use std::os::unix::fs::PermissionsExt;
        /// Gives the locked folder its writable mode back, even when an assertion fails.
        struct Unlock(PathBuf);
        impl Drop for Unlock {
            fn drop(&mut self) {
                let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
            }
        }
        let (root, job) = (disc("lcd"), temp_dir("lcj"));
        write(&job, "menu-files.lazymkv-new/sub/stale", b"s");
        let locked = job.join(MENU_FILES_NEW).join("sub");
        let _unlock = Unlock(locked.clone());
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
        if fs::remove_file(locked.join("stale")).is_ok() {
            // A user who may write anywhere (root) cannot make this failure; the test says nothing then.
            eprintln!("skipped: {} could be emptied with mode 555", locked.display());
            return;
        }
        let MenuFilesKept::Failed { reason } = run(&root, &listing(&root), &job) else {
            panic!("without menu-files the failed removal fails")
        };
        assert!(reason.starts_with(MENU_FILES_NEW), "{reason}");
        write(&job, "menu-files/marker", b"m");
        assert_eq!(run(&root, &listing(&root), &job), MenuFilesKept::AlreadyKept);
        assert_eq!(all_files(&job.join(MENU_FILES_DIR)), vec!["marker".to_string()]);
        assert_eq!(fs::read(job.join("menu-files/marker")).unwrap(), b"m");
    }

    #[test]
    fn something_else_named_menu_files_fails() {
        let (root, job) = (disc("fd"), temp_dir("fj"));
        write(&job, "menu-files", b"a file");
        assert_eq!(
            run(&root, &listing(&root), &job),
            MenuFilesKept::Failed { reason: "menu-files is not a folder".to_string() }
        );
    }

    #[test]
    fn a_leftover_temporary_folder_is_removed_first() {
        let (root, job) = (disc("ld"), temp_dir("lj"));
        write(&job, "menu-files.lazymkv-new/stale", b"s");
        assert!(matches!(run(&root, &listing(&root), &job), MenuFilesKept::Kept { files: 5, .. }));
        assert!(!all_files(&job.join(MENU_FILES_DIR)).iter().any(|p| p == "stale"));
        assert!(!job.join(MENU_FILES_NEW).exists());
    }

    #[test]
    fn a_file_shorter_or_longer_than_listed_fails_and_leaves_nothing() {
        let (root, job) = (disc("sd"), temp_dir("sj"));
        let on_disc = fs::metadata(root.join(JAR)).unwrap().len();

        let mut files = listing(&root);
        files.iter_mut().find(|f| f.path == JAR).unwrap().size = on_disc + 1;
        let MenuFilesKept::Failed { reason } = run(&root, &files, &job) else { panic!("shorter must fail") };
        assert_eq!(reason, format!("{JAR} is {on_disc} bytes, the disc listed {}", on_disc + 1));
        assert!(neither_folder(&job));

        files.iter_mut().find(|f| f.path == JAR).unwrap().size = on_disc - 1;
        let MenuFilesKept::Failed { reason } = run(&root, &files, &job) else { panic!("longer must fail") };
        assert_eq!(reason, format!("{JAR} is longer than the {} bytes the disc listed", on_disc - 1));
        assert!(neither_folder(&job));
    }

    #[test]
    fn a_file_far_longer_than_listed_is_not_read_to_its_end() {
        let (root, job) = (temp_dir("xd"), temp_dir("xj"));
        write(&root, "BDMV/BDJO/00000.bdjo", &vec![1u8; 3 * 1024 * 1024]);
        let mut files = listing(&root);
        files[0].size = 10;
        let biggest = Cell::new(0u64);
        let watch = || {
            if let Ok(meta) = fs::metadata(job.join(MENU_FILES_NEW).join("BDMV/BDJO/00000.bdjo")) {
                biggest.set(biggest.get().max(meta.len()));
            }
            None
        };
        let kept = keep_menu_files(&root, &files, &job, CAP_BYTES, CAP_FILES, &watch);
        assert_eq!(
            kept,
            MenuFilesKept::Failed {
                reason: "BDMV/BDJO/00000.bdjo is longer than the 10 bytes the disc listed".to_string()
            }
        );
        assert!(biggest.get() <= 10, "the copy held {} bytes", biggest.get());
        assert!(neither_folder(&job));
    }

    /// A source that never ends and counts the bytes it hands out.
    struct Endless<'a>(&'a Cell<u64>);
    impl Read for Endless<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.0.set(self.0.get() + buf.len() as u64);
            buf.fill(1);
            Ok(buf.len())
        }
    }

    #[test]
    fn a_source_far_longer_than_listed_is_read_one_byte_past_the_listing_and_no_further() {
        let served = Cell::new(0);
        let file = DiscFile { path: "BDMV/JAR/00000.jar".to_string(), size: 10 };
        let mut sink = Vec::new();
        let result = copy_bytes(&mut Endless(&served), &mut sink, &file, &never);
        let Err(Interrupted::Failed(reason)) = result else { panic!("a long source must fail") };
        assert_eq!(reason, "BDMV/JAR/00000.jar is longer than the 10 bytes the disc listed");
        assert_eq!(served.get(), 11);
        assert!(sink.len() <= 10);
    }

    #[test]
    fn a_file_that_is_gone_fails_and_leaves_nothing() {
        let (root, job) = (disc("gd"), temp_dir("gj"));
        let files = listing(&root);
        fs::remove_file(root.join(JAR)).unwrap();
        let MenuFilesKept::Failed { reason } = run(&root, &files, &job) else { panic!("must fail") };
        assert!(reason.starts_with("BDMV/JAR/00000.jar: "), "{reason}");
        assert!(neither_folder(&job));
    }

    #[test]
    fn a_stop_between_files_or_chunks_leaves_nothing() {
        for stop in [Stop::Cancelled, Stop::OutOfTime] {
            let (root, job) = (disc("td"), temp_dir("tj"));
            let calls = Cell::new(0);
            let from_third = || {
                calls.set(calls.get() + 1);
                (calls.get() >= 3).then_some(stop)
            };
            let kept = keep_menu_files(&root, &listing(&root), &job, CAP_BYTES, CAP_FILES, &from_third);
            assert_eq!(kept, MenuFilesKept::Stopped(stop));
            assert!(neither_folder(&job));
        }

        let (root, job) = (temp_dir("td2"), temp_dir("tj2"));
        write(&root, "BDMV/BDJO/00000.bdjo", &vec![1u8; 3 * 1024 * 1024]);
        let calls = Cell::new(0);
        let at_second_chunk = || {
            calls.set(calls.get() + 1);
            // call 1 is before the file, call 2 after its first chunk
            (calls.get() == 2).then_some(Stop::Cancelled)
        };
        let kept = keep_menu_files(&root, &listing(&root), &job, CAP_BYTES, CAP_FILES, &at_second_chunk);
        assert_eq!(kept, MenuFilesKept::Stopped(Stop::Cancelled));
        assert_eq!(calls.get(), 2, "the source was read on after the stop");
        assert!(neither_folder(&job));

        // A 3 MiB file asks at least once a MiB.
        let (root, job) = (temp_dir("td3"), temp_dir("tj3"));
        write(&root, "BDMV/BDJO/00000.bdjo", &vec![1u8; 3 * 1024 * 1024]);
        let calls = Cell::new(0);
        let count = || {
            calls.set(calls.get() + 1);
            None
        };
        assert!(matches!(
            keep_menu_files(&root, &listing(&root), &job, CAP_BYTES, CAP_FILES, &count),
            MenuFilesKept::Kept { .. }
        ));
        assert!(calls.get() >= 4, "{} calls", calls.get());
    }

    #[test]
    fn a_refused_name_keeps_nothing() {
        let (root, job) = (disc("rd"), temp_dir("rj"));
        let mut files = listing(&root);
        files.push(DiscFile { path: "BDMV/JAR/../x.jar".to_string(), size: 1 });
        assert_eq!(
            run(&root, &files, &job),
            MenuFilesKept::Failed { reason: r#"a file name the job does not copy: "BDMV/JAR/../x.jar""#.to_string() }
        );
        assert!(neither_folder(&job));
    }

    fn held() -> io::Error {
        io::Error::from_raw_os_error(5)
    }

    fn retry(
        operation: &mut dyn FnMut() -> io::Result<()>,
        should_stop: &dyn Fn() -> Option<Stop>,
    ) -> Result<(), Interrupted> {
        rename_retrying(operation, &|error| error.raw_os_error() == Some(5), std::time::Duration::ZERO, should_stop)
    }

    #[test]
    fn a_rename_held_twice_then_free_is_done_at_the_third_try() {
        let calls = Cell::new(0);
        let mut operation = || {
            calls.set(calls.get() + 1);
            if calls.get() <= 2 { Err(held()) } else { Ok(()) }
        };
        assert!(retry(&mut operation, &never).is_ok());
        assert_eq!(calls.get(), 3);
    }

    #[test]
    fn a_rename_held_for_ever_fails_after_fifty_tries() {
        let calls = Cell::new(0);
        let mut operation = || {
            calls.set(calls.get() + 1);
            Err(held())
        };
        let Err(Interrupted::Failed(reason)) = retry(&mut operation, &never) else { panic!("must fail") };
        assert!(reason.starts_with("menu-files: "), "{reason}");
        assert_eq!(calls.get(), 50);
    }

    #[test]
    fn a_rename_error_that_is_not_held_fails_at_the_first_try() {
        let calls = Cell::new(0);
        let mut operation = || {
            calls.set(calls.get() + 1);
            Err(io::Error::from_raw_os_error(2))
        };
        let Err(Interrupted::Failed(reason)) = retry(&mut operation, &never) else { panic!("must fail") };
        assert!(reason.starts_with("menu-files: "), "{reason}");
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn a_stop_asked_after_the_first_failed_rename_ends_it_as_stopped() {
        let calls = Cell::new(0);
        let mut operation = || {
            calls.set(calls.get() + 1);
            Err(held())
        };
        let cancel = || Some(Stop::Cancelled);
        assert!(matches!(retry(&mut operation, &cancel), Err(Interrupted::Stopped(Stop::Cancelled))));
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn a_refused_name_with_a_control_character_is_written_escaped() {
        let (root, job) = (disc("cd"), temp_dir("cj"));
        let mut files = listing(&root);
        files.push(DiscFile { path: "BDMV/JAR/a\nb.jar".to_string(), size: 1 });
        let MenuFilesKept::Failed { reason } = run(&root, &files, &job) else { panic!("must fail") };
        assert_eq!(reason, r#"a file name the job does not copy: "BDMV/JAR/a\nb.jar""#);
        assert!(!reason.contains('\n'));
        assert!(neither_folder(&job));
    }

    #[test]
    fn size_text_gives_mebibytes_with_one_decimal() {
        assert_eq!(size_text(13_631_488), "13.0 MiB");
        assert_eq!(size_text(0), "0.0 MiB");
        assert_eq!(size_text(629_145_600), "600.0 MiB");
    }

    #[test]
    fn a_job_folder_that_is_gone_is_not_made_again() {
        let (root, base) = (disc("md"), temp_dir("mj"));
        let job = base.join("gone");
        let MenuFilesKept::Failed { reason } = run(&root, &listing(&root), &job) else { panic!("must fail") };
        assert!(reason.starts_with(MENU_FILES_NEW), "{reason}");
        assert!(!job.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_read_only_disc_gives_copies_the_job_can_delete() {
        use std::os::unix::fs::PermissionsExt;
        /// Gives every file and folder under `dir` its writable mode back, even when an assertion fails.
        struct Restore(PathBuf);
        impl Drop for Restore {
            fn drop(&mut self) {
                fn walk(dir: &Path) {
                    let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o755));
                    if let Ok(entries) = fs::read_dir(dir) {
                        for entry in entries.flatten() {
                            let path = entry.path();
                            if path.is_dir() {
                                walk(&path);
                            } else {
                                let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o644));
                            }
                        }
                    }
                }
                walk(&self.0);
            }
        }
        fn tree(dir: &Path, out: &mut Vec<PathBuf>) {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                out.push(path.clone());
                if path.is_dir() {
                    tree(&path, out);
                }
            }
        }
        let (root, job) = (disc("pd"), temp_dir("pj"));
        let _restore = Restore(root.clone());
        let files = listing(&root);
        let mut everything = Vec::new();
        tree(&root, &mut everything);
        for path in everything.iter().filter(|p| p.is_file()) {
            fs::set_permissions(path, fs::Permissions::from_mode(0o444)).unwrap();
        }
        for path in everything.iter().filter(|p| p.is_dir()) {
            fs::set_permissions(path, fs::Permissions::from_mode(0o555)).unwrap();
        }
        fs::set_permissions(&root, fs::Permissions::from_mode(0o555)).unwrap();

        assert!(matches!(run(&root, &files, &job), MenuFilesKept::Kept { files: 5, .. }));

        let mut copies = Vec::new();
        tree(&job.join(MENU_FILES_DIR), &mut copies);
        assert!(!copies.is_empty());
        for path in &copies {
            assert!(!fs::metadata(path).unwrap().permissions().readonly(), "{}", path.display());
        }
        fs::remove_dir_all(job.join(MENU_FILES_DIR)).unwrap();
    }
}
