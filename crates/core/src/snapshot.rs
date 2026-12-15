//! The pure part of a disc snapshot (R-B2, design part 4.1): which files are navigation files, which file is the AACS
//! unit key, and meta.json's values from a listing. No I/O (RP19); tools::snapshot reads and writes the files
//! (Task 12).

use crate::fingerprint::{aacs_disc_id, content_hash, disc_format, DiscFile, DiscFormat};

/// meta.json as phase 0's capture writes it (spec 15 "Recordings", R-B2), keys in this order. This is the writer's type;
/// the reader stays `recording::files::Meta`, because merging them would print `captured_unix` as a float (S9).
/// Def: T3. Use: T12, T22.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct DiscMeta {
    /// The volume's label, as the caller read it.
    pub volume_label: String,
    /// "bluray" or "dvd" from `disc_format`, None when it gives neither.
    pub format: Option<String>,
    /// TheDiscDB's content hash, `content_hash` of the listing (spec 5).
    pub fingerprint: Option<String>,
    /// The AACS disc ID, `aacs_disc_id` of the unit key file when the caller read one.
    pub disc_id: Option<String>,
    /// How many files the listing holds.
    pub file_count: usize,
    /// The listing's files' sizes, summed.
    pub total_bytes: u64,
    /// When the snapshot was taken, in Unix seconds.
    pub captured_unix: u64,
}

/// True for the small unencrypted navigation files a recording keeps under `nav/`: `BDMV/PLAYLIST/*.mpls`,
/// `BDMV/index.bdmv`, `BDMV/MovieObject.bdmv`, `BDMV/META/DL/*.xml` and `VIDEO_TS/*.IFO`, ignoring ASCII case
/// (R-B2, from capture's disc.rs:57). Def: T3. Use: T12.
pub fn is_nav_file(relative_path: &str) -> bool {
    let path = relative_path.to_ascii_uppercase();
    (path.starts_with("BDMV/PLAYLIST/") && path.ends_with(".MPLS"))
        || path == "BDMV/INDEX.BDMV"
        || path == "BDMV/MOVIEOBJECT.BDMV"
        || (path.starts_with("BDMV/META/DL/") && path.ends_with(".XML"))
        || (path.starts_with("VIDEO_TS/") && path.ends_with(".IFO"))
}

/// The most bytes of menu files a job keeps (KF-5): 512 MiB. A disc over it keeps nothing.
pub const MENU_FILES_MAX_BYTES: u64 = 512 * 1024 * 1024;

/// The most menu files a job keeps (KF-5): 4,096. A disc over it keeps nothing.
pub const MENU_FILES_MAX_FILES: usize = 4096;

/// The longest path, in bytes, a menu file may have (KF-12).
pub const MENU_FILE_PATH_MAX: usize = 150;

/// True for the files a Java menu needs: everything under `BDMV/JAR/`, `BDMV/BDJO/`, `BDMV/CLIPINF/`,
/// `BDMV/AUXDATA/` and `CERTIFICATE/`, at any depth, ignoring ASCII case (KF-3). Nothing under `AACS` or
/// `BDMV/STREAM` is one, and the folders themselves are not.
pub fn is_menu_file(relative_path: &str) -> bool {
    let path = relative_path.to_ascii_uppercase();
    ["BDMV/JAR/", "BDMV/BDJO/", "BDMV/CLIPINF/", "BDMV/AUXDATA/", "CERTIFICATE/"]
        .iter()
        .any(|folder| path.starts_with(folder) && path.len() > folder.len())
}

/// True when a disc has a Java menu: its listing holds a file under `BDMV/BDJO/` whose name ends in `.bdjo`, ignoring
/// ASCII case (KF-4).
fn has_java_menu(files: &[DiscFile]) -> bool {
    files.iter().any(|file| {
        let path = file.path.to_ascii_uppercase();
        path.starts_with("BDMV/BDJO/") && path.ends_with(".BDJO")
    })
}

/// True when a menu file's path is one the copy would refuse (KF-12): a part (split at `/`) that is empty, is `.` or
/// `..`, holds one of `\ : * ? " < > |` or a control character, or ends in a space or a dot; or a whole path longer
/// than `MENU_FILE_PATH_MAX` bytes. Also (KF-E2) a part that, cut at its first dot and compared ignoring ASCII case,
/// is a Windows device name (`CON`, `PRN`, `AUX`, `NUL`, `COM0` to `COM9`, `LPT0` to `LPT9`), because on Windows such
/// a name opens a device, not a file.
pub fn menu_file_name_refused(path: &str) -> bool {
    path.len() > MENU_FILE_PATH_MAX
        || path.split('/').any(|part| {
            is_windows_device_name(part.split('.').next().unwrap_or(""))
                || part.is_empty()
                || part == "."
                || part == ".."
                || part.ends_with(' ')
                || part.ends_with('.')
                || part.chars().any(|c| c.is_control() || "\\:*?\"<>|".contains(c))
        })
}

/// True for `CON`, `PRN`, `AUX`, `NUL`, `COM0` to `COM9` and `LPT0` to `LPT9`, ignoring ASCII case (KF-E2).
fn is_windows_device_name(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.len() == 4
            && upper.as_bytes()[3].is_ascii_digit())
}

/// What a rip job does about a disc's menu files (KF-4, KF-5, KF-12).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuFilesPlan {
    /// The listing has no `.bdjo` file under `BDMV/BDJO/`: there is no Java menu, so keep nothing.
    NoJavaMenu,
    /// A menu file's name breaks the name rule; the first one in listing order. Keep nothing.
    Refused { path: String },
    /// The menu files are more than a cap allows; their count and their bytes (saturating). Keep nothing.
    OverCap { files: usize, bytes: u64 },
    /// Keep these menu files, in listing order, with the sum of their sizes.
    Keep { files: Vec<DiscFile>, bytes: u64 },
}

/// Decide which files a job keeps (KF-3, KF-4, KF-5, KF-12). Answers in this order: `NoJavaMenu`; `Refused` with the
/// first menu file whose name breaks the name rule (only menu files are checked); `OverCap` when the count is over
/// `max_files` or the saturating sum of sizes is over `max_bytes`; else `Keep`.
pub fn menu_files_plan(files: &[DiscFile], max_bytes: u64, max_files: usize) -> MenuFilesPlan {
    if !has_java_menu(files) {
        return MenuFilesPlan::NoJavaMenu;
    }
    let menu: Vec<DiscFile> = files.iter().filter(|file| is_menu_file(&file.path)).cloned().collect();
    if let Some(bad) = menu.iter().find(|file| menu_file_name_refused(&file.path)) {
        return MenuFilesPlan::Refused { path: bad.path.clone() };
    }
    let bytes = menu.iter().fold(0u64, |sum, file| sum.saturating_add(file.size));
    if menu.len() > max_files || bytes > max_bytes {
        return MenuFilesPlan::OverCap { files: menu.len(), bytes };
    }
    MenuFilesPlan::Keep { files: menu, bytes }
}

/// The AACS unit key file of a listing: `AACS/Unit_Key_RO.inf`, else `AACS/DUPLICATE/Unit_Key_RO.inf`, matched
/// ignoring ASCII case (R-B2, from capture's disc.rs:66). Def: T3. Use: T12, T22.
pub fn unit_key_file(files: &[DiscFile]) -> Option<&DiscFile> {
    ["AACS/UNIT_KEY_RO.INF", "AACS/DUPLICATE/UNIT_KEY_RO.INF"]
        .iter()
        .find_map(|wanted| files.iter().find(|file| file.path.to_ascii_uppercase() == *wanted))
}

/// meta.json's values for a listing (spec 5, R-B2):
/// - `format` is "bluray" or "dvd" from `disc_format`;
/// - `fingerprint` is `content_hash`;
/// - `disc_id` is `aacs_disc_id(unit_key)` when the caller read the unit key, else None;
/// - `file_count` and `total_bytes` count `files`;
/// - `captured_unix` is passed in, because core reads no clock (RP19).
///
/// Def: T3. Use: T12, T22.
pub fn disc_meta(files: &[DiscFile], volume_label: &str, unit_key: Option<&[u8]>, captured_unix: u64) -> DiscMeta {
    DiscMeta {
        volume_label: volume_label.to_string(),
        format: disc_format(files).map(|format| match format {
            DiscFormat::BluRay => "bluray".to_string(),
            DiscFormat::Dvd => "dvd".to_string(),
        }),
        fingerprint: content_hash(files),
        disc_id: unit_key.map(aacs_disc_id),
        file_count: files.len(),
        total_bytes: files.iter().map(|file| file.size).sum(),
        captured_unix,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fingerprint::DiscFile;

    fn file(path: &str, size: u64) -> DiscFile {
        DiscFile { path: path.into(), size }
    }

    #[test]
    fn disc_meta_gives_phase_0s_seven_keys_in_order() {
        let files = [file("AACS/Unit_Key_RO.inf", 3), file("BDMV/STREAM/00000.m2ts", 100), file("BDMV/STREAM/00001.m2ts", 300)];
        let meta = disc_meta(&files, "MY_DISC", Some(&b"abc"[..]), 7);
        assert_eq!(
            serde_json::to_string(&meta).unwrap(),
            concat!(
                r#"{"volume_label":"MY_DISC","format":"bluray","fingerprint":"881150E67DD260B285FD74856BFEEBE2","#,
                r#""disc_id":"A9993E364706816ABA3E25717850C26C9CD0D89D","file_count":3,"total_bytes":403,"captured_unix":7}"#
            )
        );
    }

    #[test]
    fn a_dvd_has_format_dvd_and_no_disc_id_without_a_unit_key() {
        let files = [file("VIDEO_TS/VIDEO_TS.IFO", 10), file("VIDEO_TS/VTS_01_1.VOB", 2000)];
        assert_eq!(
            disc_meta(&files, "DVD_DISC", None, 0),
            DiscMeta {
                volume_label: "DVD_DISC".into(),
                format: Some("dvd".into()),
                fingerprint: Some("106D7957633694DC87F528C84A4C73FA".into()),
                disc_id: None,
                file_count: 2,
                total_bytes: 2010,
                captured_unix: 0,
            }
        );
        let empty = disc_meta(&[], "", None, 0);
        assert_eq!((empty.format, empty.fingerprint, empty.file_count, empty.total_bytes), (None, None, 0, 0));
    }

    #[test]
    fn the_unit_key_is_found_in_either_aacs_folder() {
        let main = file("AACS/Unit_Key_RO.inf", 3);
        let duplicate = file("AACS/DUPLICATE/Unit_Key_RO.inf", 4);
        let found = |files: &[DiscFile]| unit_key_file(files).map(|file| file.path.clone());
        assert_eq!(found(&[duplicate.clone(), main.clone()]), Some(main.path.clone()), "the main folder wins");
        assert_eq!(found(&[duplicate.clone()]), Some(duplicate.path.clone()));
        assert_eq!(found(&[file("aacs/unit_key_ro.inf", 3)]), Some("aacs/unit_key_ro.inf".to_string()));
        assert_eq!(found(&[file("AACS/Unit_Key_RW.inf", 3)]), None);
        assert_eq!(found(&[]), None);
    }

    #[test]
    fn navigation_files_are_recognised() {
        assert!(is_nav_file("BDMV/PLAYLIST/00800.mpls"));
        assert!(is_nav_file("BDMV/index.bdmv"));
        assert!(is_nav_file("BDMV/MovieObject.bdmv"));
        assert!(is_nav_file("BDMV/META/DL/bdmt_eng.xml"));
        assert!(is_nav_file("VIDEO_TS/VTS_01_0.IFO"));
        assert!(!is_nav_file("BDMV/STREAM/00001.m2ts"));
        assert!(!is_nav_file("VIDEO_TS/VTS_01_1.VOB"));
        assert!(!is_nav_file("AACS/Unit_Key_RO.inf"));
    }

    #[test]
    fn menu_files_are_the_five_folders_at_any_depth_and_in_any_case() {
        for path in [
            "BDMV/JAR/00000.jar",
            "BDMV/JAR/00000/img/a.png",
            "bdmv/bdjo/00000.bdjo",
            "BDMV/CLIPINF/00001.clpi",
            "BDMV/AUXDATA/sound.bdmv",
            "CERTIFICATE/app.discroot.crt",
            "CERTIFICATE/BACKUP/id.bdmv",
        ] {
            assert!(is_menu_file(path), "{path}");
        }
        for path in [
            "BDMV/STREAM/00001.m2ts",
            "AACS/Unit_Key_RO.inf",
            "BDMV/BACKUP/BDJO/00000.bdjo",
            "BDMV/index.bdmv",
            "BDMV/PLAYLIST/00001.mpls",
            "BDMV/META/DL/bdmt_eng.xml",
            "BDMV/JAR",
            "CERTIFICATE",
            "BDMV/JARS/a",
            "VIDEO_TS/VTS_01_0.IFO",
            "X/BDMV/JAR/a.jar",
        ] {
            assert!(!is_menu_file(path), "{path}");
        }
    }

    #[test]
    fn a_disc_without_a_bdjo_file_has_no_java_menu() {
        let files = [file("BDMV/CLIPINF/00001.clpi", 10), file("BDMV/JAR/00000.jar", 10), file("BDMV/BACKUP/BDJO/0.bdjo", 1)];
        assert_eq!(menu_files_plan(&files, 100, 10), MenuFilesPlan::NoJavaMenu);
    }

    #[test]
    fn the_plan_keeps_the_menu_files_in_listing_order_and_nothing_else() {
        let files = [
            file("AACS/Unit_Key_RO.inf", 1),
            file("BDMV/BDJO/00000.bdjo", 2),
            file("BDMV/CLIPINF/00001.clpi", 3),
            file("BDMV/STREAM/00001.m2ts", 1 << 40),
            file("BDMV/index.bdmv", 4),
            file("CERTIFICATE/id.bdmv", 5),
        ];
        assert_eq!(
            menu_files_plan(&files, 10, 3),
            MenuFilesPlan::Keep { files: vec![files[1].clone(), files[2].clone(), files[5].clone()], bytes: 10 }
        );
    }

    #[test]
    fn one_byte_or_one_file_over_a_cap_keeps_nothing() {
        let files = [file("BDMV/BDJO/00000.bdjo", 6), file("BDMV/JAR/00000.jar", 5)];
        assert_eq!(menu_files_plan(&files, 10, 9), MenuFilesPlan::OverCap { files: 2, bytes: 11 });
        assert_eq!(menu_files_plan(&files, 11, 1), MenuFilesPlan::OverCap { files: 2, bytes: 11 });
        assert!(matches!(menu_files_plan(&files, 11, 2), MenuFilesPlan::Keep { .. }));
        let huge = [file("BDMV/BDJO/00000.bdjo", u64::MAX), file("BDMV/JAR/00000.jar", u64::MAX)];
        assert_eq!(menu_files_plan(&huge, 10, 9), MenuFilesPlan::OverCap { files: 2, bytes: u64::MAX });
    }

    #[test]
    fn a_windows_device_name_in_a_menu_folder_refuses_the_whole_plan() {
        let plan = |path: &str| menu_files_plan(&[file("BDMV/BDJO/00000.bdjo", 1), file(path, 1)], 100, 10);
        for bad in ["BDMV/JAR/con", "BDMV/JAR/NUL.jar", "BDMV/JAR/aux.tar.gz", "BDMV/JAR/com1/a.png", "CERTIFICATE/lpt9.crt"] {
            assert_eq!(plan(bad), MenuFilesPlan::Refused { path: bad.to_string() }, "{bad}");
        }
        for good in [
            "BDMV/JAR/console.jar",
            "BDMV/JAR/com10.jar",
            "BDMV/JAR/nul_.jar",
            "BDMV/JAR/a.con",
            "BDMV/JAR/com.jar",
            "BDMV/JAR/00000.jar",
        ] {
            assert!(matches!(plan(good), MenuFilesPlan::Keep { .. }), "{good}");
        }
    }

    #[test]
    fn a_path_of_150_bytes_is_kept_and_one_of_151_is_refused() {
        let exact = format!("BDMV/JAR/{}.jar", "a".repeat(150 - "BDMV/JAR/.jar".len()));
        assert_eq!(exact.len(), MENU_FILE_PATH_MAX);
        let over = format!("BDMV/JAR/{}.jar", "a".repeat(151 - "BDMV/JAR/.jar".len()));
        let plan = |path: &str| menu_files_plan(&[file("BDMV/BDJO/00000.bdjo", 1), file(path, 1)], 100, 10);
        assert!(matches!(plan(&exact), MenuFilesPlan::Keep { .. }));
        assert_eq!(plan(&over), MenuFilesPlan::Refused { path: over.clone() });
    }

    #[test]
    fn a_strange_name_outside_the_menu_folders_refuses_nothing() {
        let files = [file("BDMV/BDJO/00000.bdjo", 1), file("BDMV/STREAM/a:b.m2ts", 1), file("X/con", 1)];
        assert_eq!(menu_files_plan(&files, 100, 10), MenuFilesPlan::Keep { files: vec![files[0].clone()], bytes: 1 });
    }

    #[test]
    fn a_name_the_copy_does_not_take_refuses_the_whole_plan() {
        let long = format!("BDMV/JAR/{}.jar", "a".repeat(200));
        for bad in [
            "BDMV/JAR/../x.jar",
            "BDMV/JAR//x.jar",
            "BDMV/JAR/a:b.jar",
            "BDMV/JAR/a\\b.jar",
            "BDMV/JAR/a.jar.",
            "BDMV/JAR/a.jar ",
            "BDMV/JAR/a\u{1}.jar",
            "BDMV/JAR/a?.jar",
            long.as_str(),
        ] {
            let files = [file("BDMV/BDJO/00000.bdjo", 1), file(bad, 1)];
            assert_eq!(menu_files_plan(&files, 100, 10), MenuFilesPlan::Refused { path: bad.to_string() }, "{bad}");
        }
    }
}
