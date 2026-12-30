//! What the app keeps for its next run, in its data folder.

use std::fs;
use std::path::Path;

use crate::scale::Zoom;

/// The empty file that says the window was closed once, so that "lazymkv keeps working" is not said again (Ruling
/// SH-R10).
const CLOSED_ONCE: &str = "app-closed-once";

/// The file with the app's own zoom, as its percentage (SP-R23, SP-E63).
const ZOOM: &str = "app-zoom";

/// Whether the window was closed in an earlier run, as far as `folder` tells.
pub fn closed_once(folder: &Path) -> bool {
    folder.join(CLOSED_ONCE).exists()
}

/// Keeps in `folder` that the window was closed. A failure is swallowed: the user is told once more, in the next run.
pub fn remember_closed(folder: &Path) {
    let _ = fs::write(folder.join(CLOSED_ONCE), "");
}

/// The zoom that `folder` keeps. None when there is no file, when it does not read, and when it holds no step.
pub fn zoom(folder: &Path) -> Option<Zoom> {
    let percent = fs::read_to_string(folder.join(ZOOM)).ok()?;
    Zoom::from_percent(percent.trim().parse().ok()?)
}

/// Keeps `zoom` in `folder`. A failure is swallowed: the next run then has the one before.
pub fn remember_zoom(folder: &Path, zoom: Zoom) {
    let _ = fs::write(folder.join(ZOOM), zoom.percent().to_string());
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

    /// SP-E63.
    #[test]
    fn the_zoom_is_kept_and_only_a_step_counts() {
        let folder = std::env::temp_dir().join(format!("lazymkv-app-model-zoom-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        remember_zoom(&folder, Zoom::MAX); // there is no such folder, and none is made
        assert!(zoom(&folder).is_none() && !folder.exists());
        fs::create_dir_all(&folder).unwrap();
        assert_eq!(zoom(&folder), None);
        for kept in [Zoom::MAX, Zoom::default().larger(), Zoom::default()] {
            remember_zoom(&folder, kept);
            assert_eq!(zoom(&folder), Some(kept));
        }
        let file = folder.join("app-zoom");
        assert_eq!(fs::read_to_string(&file).unwrap(), "100");
        for other in ["", "large", "130", "-100", "150%", "100000", "0"] {
            fs::write(&file, other).unwrap();
            assert_eq!(zoom(&folder), None, "{other}");
        }
        // As an editor leaves it.
        fs::write(&file, "150\r\n").unwrap();
        assert_eq!(zoom(&folder).map(Zoom::percent), Some(150));
        fs::write(&file, [0xff, 0xfe]).unwrap();
        assert_eq!(zoom(&folder), None);
        fs::remove_dir_all(&folder).unwrap();
    }

    /// The uninstaller deletes the app's files by this list (TS-R27).
    #[test]
    fn the_uninstaller_knows_both_files() {
        for name in [CLOSED_ONCE, ZOOM] {
            assert!(lazymkv_core::data_folder::APP_FILES.contains(&name), "{name}");
        }
    }
}
