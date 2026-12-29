//! lazymkv's own folders, which no folder of the settings may lie in or hold (the installer's small protections).

use std::path::{Path, PathBuf};

/// The folder of a release that its programs are in.
const BIN: &str = "bin";

/// lazymkv's own folders for the engine's program `exe`, its data folder `data` and the desktop app's folder `app`, in
/// that order (SP-R1). The program's folder is a whole release, the one above `bin`; a program that is in no `bin`, as
/// a developer's build, has only the folder it is in. So has one whose `bin` is at the top of a drive or a share, or
/// else the whole drive would be lazymkv's own. What is None is left out. Def: the installer's small protections. Use:
/// the native engine, for `EngineConfig::own_folders`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn own_folders(exe: Option<&Path>, data: &Path, app: Option<PathBuf>) -> Vec<PathBuf> {
    let program = exe.and_then(Path::parent).map(|folder| {
        let in_bin = folder.file_name().is_some_and(|name| name.eq_ignore_ascii_case(BIN));
        folder.parent().filter(|above| in_bin && above.parent().is_some()).unwrap_or(folder)
    });
    program.into_iter().chain([data]).map(Path::to_path_buf).chain(app).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_is_its_folder_above_bin_and_a_build_is_its_own() {
        let (data, app) = (Path::new("data"), PathBuf::from("lazymkv-app"));
        let build = Path::new("target").join("debug").join("lazymkv-engine.exe");
        for bin in ["bin", "BIN"] {
            let release = Path::new("lazymkv").join(bin).join("lazymkv-engine.exe");
            let own = own_folders(Some(&release), data, Some(app.clone()));
            assert_eq!(own, [PathBuf::from("lazymkv"), data.into(), app.clone()], "{bin}");
        }
        assert_eq!(own_folders(Some(&build), data, None), [Path::new("target").join("debug"), data.into()]);
        assert_eq!(own_folders(None, data, None), [data.to_path_buf()]);
    }

    #[test]
    fn a_release_at_the_top_of_a_drive_is_its_bin_only() {
        let data = Path::new("data");
        let own = own_folders(Some(Path::new("/bin/lazymkv-engine")), data, None);
        assert_eq!(own, [PathBuf::from("/bin"), data.into()]);
        #[cfg(windows)]
        for bin in [r"C:\bin", r"\\homeserver\apps\bin"] {
            let own = own_folders(Some(&Path::new(bin).join("lazymkv-engine.exe")), data, None);
            assert_eq!(own, [PathBuf::from(bin), data.into()]);
        }
    }
}
