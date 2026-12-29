//! Opening up a menu session's folder tree (agent mode): a disc's program can give a folder it makes an access list
//! that keeps the user out, and the user who owns such a folder can give it another list and then remove it.

use std::io;
use std::path::Path;

/// `crate::open_up_folders`.
pub(crate) fn open_up_folders(_base: &Path, _names: &[&str]) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;

    use lazymkv_core::testsupport::{Scratch, ScratchExt};
    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_BAD_PATHNAME, ERROR_DIRECTORY};

    use super::*;
    use crate::win::read_path;
    use crate::win::resist::{as_ordinary_user, resist, Resists};

    /// A junction at `at` to the folder `target`.
    fn junction(at: &Path, target: &Path) {
        let made = Command::new("cmd").args(["/c", "mklink", "/J"]).arg(at).arg(target).output().unwrap();
        assert!(made.status.success(), "mklink /J failed");
    }

    /// The Windows error number of a call that must have failed.
    fn number(result: io::Result<()>) -> u32 {
        result.expect_err("the call must fail").raw_os_error().expect("a Windows error number") as u32
    }

    /// A folder beside `run`, which holds the folder `e001` with one file.
    fn outside(scratch: &Scratch) -> PathBuf {
        scratch.write("outside/e001/x.txt", "outside");
        scratch.0.join("outside")
    }

    #[test]
    fn every_folder_that_the_user_owns_opens_up() {
        let scratch = Scratch::new("open-up");
        let run = scratch.0.join("run");
        as_ordinary_user(|| {
            for resists in [Resists::Listing, Resists::Everything] {
                scratch.write("run/j1/a/e001/outer/inner/f.txt", "left");
                let session = run.join("j1/a/e001");
                resist(&session.join("outer/inner"), resists);
                resist(&session.join("outer"), resists);
                let shut = fs::read_dir(session.join("outer")).map(|_| ()).expect_err("the list keeps the user out");
                assert_eq!(shut.raw_os_error(), Some(ERROR_ACCESS_DENIED as i32), "{resists:?}");
                open_up_folders(&run, &["j1", "a", "e001"]).unwrap();
                assert_eq!(fs::read(session.join("outer/inner/f.txt")).unwrap(), b"left", "{resists:?}");
                fs::remove_dir_all(&session).unwrap();
            }
        });
    }

    #[test]
    fn a_folder_without_an_owner_goes_when_it_is_empty_and_else_stays() {
        let scratch = Scratch::new("open-up-ownerless");
        let run = scratch.0.join("run");
        as_ordinary_user(|| {
            for resists in [Resists::ListingOwnerless, Resists::EverythingOwnerless] {
                let session = run.join("e001");
                scratch.write("run/e001/full/f.txt", "left");
                fs::create_dir(session.join("empty")).unwrap();
                for name in ["full", "empty"] {
                    resist(&session.join(name), resists);
                }
                open_up_folders(&run, &["e001"]).unwrap();
                assert!(fs::symlink_metadata(session.join("empty")).is_err(), "{resists:?}: the empty folder is gone");
                assert!(fs::symlink_metadata(session.join("full")).is_ok(), "{resists:?}: the other is there");
                // What is in it can still be deleted by whoever knows its name.
                fs::remove_file(session.join("full/f.txt")).unwrap();
                open_up_folders(&run, &["e001"]).unwrap();
                fs::remove_dir(&session).unwrap();
            }
        });
    }

    #[test]
    fn a_link_or_a_file_in_the_folders_place_is_refused() {
        let scratch = Scratch::new("open-up-link");
        let (run, outside) = (scratch.0.join("run"), outside(&scratch));
        scratch.write("run/file", "a file");
        junction(&run.join("e001"), &outside);
        junction(&run.join("a"), &outside);
        let lists = || [&outside, &outside.join("e001"), &run.join("file")].map(|path| read_path(path).unwrap());
        let before = lists();
        as_ordinary_user(|| {
            assert_eq!(number(open_up_folders(&run, &["e001"])), ERROR_DIRECTORY);
            assert_eq!(number(open_up_folders(&run, &["file"])), ERROR_DIRECTORY);
            // A real folder, but behind a junction.
            assert_eq!(number(open_up_folders(&run, &["a", "e001"])), ERROR_BAD_PATHNAME);
        });
        assert!(lists() == before, "no list was changed");
    }

    #[test]
    fn a_junction_below_the_folder_is_not_followed_and_a_file_keeps_its_list() {
        let scratch = Scratch::new("open-up-below");
        let (run, outside) = (scratch.0.join("run"), outside(&scratch));
        scratch.write("run/e001/shut/f.txt", "left");
        let shut = run.join("e001/shut");
        junction(&shut.join("link"), &outside);
        fs::hard_link(outside.join("e001/x.txt"), shut.join("second-name.txt")).unwrap();
        let of = |path: &Path| read_path(path).unwrap();
        let before = [&outside, &outside.join("e001"), &outside.join("e001/x.txt")].map(|path| of(path));
        as_ordinary_user(|| {
            resist(&shut, Resists::Listing);
            open_up_folders(&run, &["e001"]).unwrap();
            assert_eq!(fs::read_dir(&shut).unwrap().count(), 3, "the folder itself is open");
        });
        let after = [&outside, &outside.join("e001"), &outside.join("e001/x.txt")].map(|path| of(path));
        assert!(after == before, "nothing outside was changed");
    }
}
