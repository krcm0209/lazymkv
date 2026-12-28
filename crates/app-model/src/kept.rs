//! What the app keeps for its next run, in its data folder.

use std::fs;
use std::path::Path;

/// The empty file that says the window was closed once, so that "lazymkv keeps working" is not said again (Ruling
/// SH-R10).
const CLOSED_ONCE: &str = "app-closed-once";

/// Whether the window was closed in an earlier run, as far as `folder` tells.
pub fn closed_once(folder: &Path) -> bool {
    folder.join(CLOSED_ONCE).exists()
}

/// Keeps in `folder` that the window was closed. A failure is swallowed: the user is told once more, in the next run.
pub fn remember_closed(folder: &Path) {
    let _ = fs::write(folder.join(CLOSED_ONCE), "");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closed_window_is_remembered() {
        let folder = std::env::temp_dir().join(format!("lazymkv-app-model-kept-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        remember_closed(&folder); // there is no such folder, and none is made
        assert!(!closed_once(&folder) && !folder.exists());
        fs::create_dir_all(&folder).unwrap();
        assert!(!closed_once(&folder));
        remember_closed(&folder);
        remember_closed(&folder);
        assert!(closed_once(&folder));
        fs::remove_dir_all(&folder).unwrap();
    }
}
