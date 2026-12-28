//! The folders a runtime of the second form is given (agent mode's menu runtime, step 3, MR3-R8): each is made a real
//! path, as the system names it, and one the launcher or Java could not take is refused here, in words of its own,
//! before the launcher is called. No sentence holds a path.

use std::fs;
use std::path::{Component, Path, PathBuf, Prefix};

/// The most characters of the work folder's path: a session's folder stands below it.
pub const WORK_PATH_MAX: usize = 100;
/// The most characters of the path of the programs' folder, and of Java's home.
pub const PROGRAMS_PATH_MAX: usize = 200;

/// Why a folder cannot be handed to the launcher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathProblem {
    /// A character that is not ASCII.
    Ascii,
    /// A `;`, which ends an entry of a search path.
    Semicolon,
    /// More characters than its bound.
    Long,
    /// It cannot be resolved, or it is on the network.
    Unreal,
}

impl PathProblem {
    /// The fixed words of the refusal, to stand after what the path is.
    pub fn sentence(self) -> &'static str {
        match self {
            PathProblem::Ascii => "its path has a letter outside ASCII",
            PathProblem::Semicolon => "its path has a semicolon",
            PathProblem::Long => "its path is too long",
            PathProblem::Unreal => "its path cannot be read",
        }
    }
}

/// The real path of `path`: the standard library's canonical form, on Windows without its `\\?\` prefix. `Unreal` when
/// it cannot be resolved, or when it leads to the network.
pub fn real_path(path: &Path) -> Result<PathBuf, PathProblem> {
    fs::canonicalize(path).ok().and_then(|real| without_prefix(&real)).ok_or(PathProblem::Unreal)
}

/// `real` with `X:\` in place of `\\?\X:\`; `None` for a path of Windows that is not on a drive with a letter. A path
/// without a prefix, as every path of the other systems is, stays as it is.
fn without_prefix(real: &Path) -> Option<PathBuf> {
    let Some(Component::Prefix(prefix)) = real.components().next() else { return Some(real.to_path_buf()) };
    match prefix.kind() {
        Prefix::Disk(_) => Some(real.to_path_buf()),
        Prefix::VerbatimDisk(letter) => {
            let mut path = PathBuf::from(format!("{}:\\", char::from(letter)));
            path.extend(real.components().filter(|part| matches!(part, Component::Normal(_))));
            Some(path)
        }
        _ => None,
    }
}

/// The first thing that keeps `path` from being handed on: a character outside ASCII, then a `;`, then more than `max`
/// characters. `None` when there is none.
pub fn path_problem(path: &Path, max: usize) -> Option<PathProblem> {
    let Some(text) = path.to_str().filter(|text| text.is_ascii()) else { return Some(PathProblem::Ascii) };
    if text.contains(';') {
        return Some(PathProblem::Semicolon);
    }
    (text.len() > max).then_some(PathProblem::Long)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lazymkv_core::testsupport::Scratch;

    #[test]
    fn a_path_is_refused_for_one_of_three_things() {
        let problem = |text: &str| path_problem(Path::new(text), WORK_PATH_MAX);
        assert_eq!(problem("/made up/caf\u{e9}"), Some(PathProblem::Ascii));
        assert_eq!(problem("/made;up"), Some(PathProblem::Semicolon));
        assert_eq!(problem(&"a".repeat(101)), Some(PathProblem::Long));
        assert_eq!(problem(&"a".repeat(100)), None);
        assert_eq!(problem("/made up/work"), None);
        // The order of the three.
        assert_eq!(problem(&format!("\u{e9};{}", "a".repeat(101))), Some(PathProblem::Ascii));
        assert_eq!(problem(&format!(";{}", "a".repeat(101))), Some(PathProblem::Semicolon));
        let sentences = [PathProblem::Ascii, PathProblem::Semicolon, PathProblem::Long, PathProblem::Unreal];
        assert_eq!(
            sentences.map(PathProblem::sentence),
            [
                "its path has a letter outside ASCII",
                "its path has a semicolon",
                "its path is too long",
                "its path cannot be read"
            ]
        );
    }

    #[test]
    fn a_real_path_has_no_prefix() {
        let scratch = Scratch::new("places-real");
        fs::create_dir(scratch.0.join("inner")).unwrap();
        let real = real_path(&scratch.0.join(".").join("inner")).unwrap();
        assert!(real.is_absolute() && real.is_dir());
        assert!(!real.to_str().unwrap().starts_with(r"\\"), "{real:?}");
        assert_eq!(fs::canonicalize(&real).unwrap(), fs::canonicalize(scratch.0.join("inner")).unwrap());
        assert_eq!(real_path(&real), Ok(real.clone()), "a real path stays as it is");
        assert_eq!(real_path(&scratch.0.join("missing")), Err(PathProblem::Unreal));
        #[cfg(windows)]
        {
            assert_eq!(without_prefix(Path::new(r"\\?\C:\a b\c")), Some(PathBuf::from(r"C:\a b\c")));
            assert_eq!(without_prefix(Path::new(r"\\?\UNC\server\share\a")), None);
            assert_eq!(without_prefix(Path::new(r"\\server\share\a")), None);
        }
    }
}
