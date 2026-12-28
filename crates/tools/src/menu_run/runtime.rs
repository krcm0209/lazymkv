//! The runtime file (ST-6): the JSON file that names the contained runtime's driver and the SHA-256 of every file of
//! it, and the check of those files. It has two forms. The first (`Layout::V1`) also names one root folder, which holds
//! the programs and the work, and its own launcher; the second (`Layout::V2`) stands in the programs' folder, and its
//! caller gives it the launcher, the work folder and Java's home (`Places`). lazymkv only checks that the files are
//! still the ones the file names before it starts the launcher. No error text holds a path of the machine: an error is
//! a fixed sentence or the relative name of a file.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use lazymkv_platform::{read_plain, PLAIN_MORE_THAN_ONE_LINK, PLAIN_NOT_A_PLAIN_FILE, PLAIN_TOO_LARGE};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use super::plain_name;

/// The `form` of a runtime file of the first form (ST-6).
pub const RUNTIME_FORM: &str = "lazymkv menu runtime v1";
/// The `form` of a runtime file of the second form (MR3-R2).
pub const RUNTIME_FORM_V2: &str = "lazymkv menu runtime v2";
/// The most bytes of a runtime file that are read: 1 MiB (ST-6).
const RUNTIME_MAX_BYTES: u64 = 1024 * 1024;
/// The most bytes of one runtime file that are read for its hash: 256 MiB (ST-6).
const FILE_MAX_BYTES: u64 = 256 * 1024 * 1024;
/// The most characters of a v2 file's `libbluray` (MR3-R2).
const VERSION_MAX: usize = 16;
/// The refusal of a file whose keys are not exactly its form's.
const NOT_ITS_KEYS: &str = "the runtime file does not hold exactly its keys";
/// The refusal of a v1 launcher that is not a relative name.
const LAUNCHER_NOT_A_NAME: &str = "the runtime's launcher is not a relative name";

/// Where the launcher puts the session's result (ST-6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultForm {
    /// The launcher prints a last line `SBRUN rc=...` on standard output (the Windows launcher).
    LastLine,
    /// The launcher's own exit code is the result.
    ExitCode,
}

/// Which form a runtime file has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// One root folder holds the programs and the work, and the file names its own launcher.
    V1,
    /// The programs' folder is the folder the file is in, and the caller gives the `Places`.
    V2,
}

/// What a v2 file needs from its caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Places {
    /// The launcher's full path.
    pub launcher: PathBuf,
    /// The folder of the disc trees and the sessions.
    pub work: PathBuf,
    /// Java's home.
    pub java_home: PathBuf,
}

/// What a runtime file says, before any place is known. `driver`, `launcher` and the keys of `files` are relative
/// names with `/` between their parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeFile {
    /// The file's form.
    pub layout: Layout,
    /// The folder the files are in: v1's `root`, exactly as the file spells it; for v2 the folder the file is in, as
    /// its path was given. Never canonicalized.
    pub programs: PathBuf,
    /// How the launcher reports the result.
    pub result: ResultForm,
    /// The driver's relative name.
    pub driver: String,
    /// The SHA-256 of every file, in lower-case hex, by relative name.
    pub files: BTreeMap<String, String>,
    /// libbluray's version; v2 only.
    pub libbluray: Option<String>,
    /// The launcher's relative name; v1 only.
    pub launcher: Option<String>,
    /// The options the launcher gets before the driver; v1 only, empty for v2.
    pub launcher_options: Vec<String>,
}

impl RuntimeFile {
    /// The runtime with its places. A v1 file names its own, so `places` is not looked at for it; a v2 file without
    /// them is refused. Err is a fixed sentence.
    pub fn with(self, places: Option<&Places>) -> Result<Runtime, String> {
        let (work, launcher, java_home) = match self.layout {
            Layout::V1 => {
                let launcher = self.launcher.as_deref().ok_or(LAUNCHER_NOT_A_NAME)?;
                (self.programs.clone(), joined(&self.programs, launcher), None)
            }
            Layout::V2 => {
                let places = places.ok_or("the runtime file needs a launcher, a work folder and Java's folder")?;
                (places.work.clone(), places.launcher.clone(), Some(places.java_home.clone()))
            }
        };
        Ok(Runtime {
            layout: self.layout,
            programs: self.programs,
            work,
            launcher,
            java_home,
            result: self.result,
            launcher_options: self.launcher_options,
            driver: self.driver,
            files: self.files,
            libbluray: self.libbluray,
        })
    }
}

/// A runtime with every place known: what a session is played with, in either form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Runtime {
    /// The form of its file.
    pub layout: Layout,
    /// The folder the files are in; see `RuntimeFile::programs`.
    pub programs: PathBuf,
    /// The folder of the disc trees (`disc`) and the sessions (`run`); in v1 the same folder as `programs`.
    pub work: PathBuf,
    /// The launcher's full path.
    pub launcher: PathBuf,
    /// Java's home; v2 only.
    pub java_home: Option<PathBuf>,
    /// How the launcher reports the result.
    pub result: ResultForm,
    /// The options the launcher gets before the driver.
    pub launcher_options: Vec<String>,
    /// The driver's relative name.
    pub driver: String,
    /// The SHA-256 of every file, in lower-case hex, by relative name.
    pub files: BTreeMap<String, String>,
    /// libbluray's version; v2 only.
    pub libbluray: Option<String>,
}

impl Runtime {
    /// The path of a program or another file of the runtime: `programs` joined with the relative name `name`.
    pub fn path_of(&self, name: &str) -> PathBuf {
        joined(&self.programs, name)
    }
}

/// `name`, a name with `/` between its parts, joined to `folder` part by part with the platform's separator (ST-6).
/// Nothing is canonicalized, so the path is fit to give to a process.
fn joined(folder: &Path, name: &str) -> PathBuf {
    name.split('/').fold(folder.to_path_buf(), |path, part| path.join(part))
}

/// The keys a v1 file holds, and no others.
const KEYS: [&str; 7] = ["form", "root", "launcher", "result", "launcher_options", "driver", "files"];
/// The keys a v2 file holds, and no others (MR3-R2).
const KEYS_V2: [&str; 5] = ["form", "result", "driver", "libbluray", "files"];

/// True for a relative name: parts with `/` between them, each a `plain_name`.
fn relative_name(name: &str) -> bool {
    name.split('/').all(plain_name)
}

/// True for 64 lower-case hex digits.
fn is_sha256_hex(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// The fixed words for a refused read of the runtime file.
fn read_words(error: &io::Error) -> &'static str {
    match error.to_string().as_str() {
        PLAIN_NOT_A_PLAIN_FILE => "the runtime file is not a plain file",
        PLAIN_MORE_THAN_ONE_LINK => "the runtime file has more than one link",
        PLAIN_TOO_LARGE => "the runtime file is too large",
        _ => "the runtime file cannot be read",
    }
}

/// The relative name `value` holds, when it is one.
fn name_of(value: &Value) -> Option<&str> {
    value.as_str().filter(|name| relative_name(name))
}

/// What the runtime file at `path` says, before any place is known. Err is a fixed sentence (ST-6).
pub fn read_runtime_file(path: &Path) -> Result<RuntimeFile, String> {
    parse_runtime_file(&read_runtime_bytes(path)?, path)
}

/// The runtime of the file at `path`, with the `places` a v2 file needs. Err is a fixed sentence (ST-6).
pub fn read_runtime(path: &Path, places: Option<&Places>) -> Result<Runtime, String> {
    read_runtime_file(path)?.with(places)
}

/// The bytes of the runtime file at `path`, read as `read_runtime` reads them: a plain file with one link of at most
/// 1 MiB. Err is a fixed sentence (ST-6, T5-3).
pub fn read_runtime_bytes(path: &Path) -> Result<Vec<u8>, String> {
    read_plain(path, RUNTIME_MAX_BYTES).map_err(|error| read_words(&error).to_string())
}

/// The runtime the bytes of the runtime file `file` hold, already read; the same rules as `read_runtime`. Err is a
/// fixed sentence (ST-6, T5-3).
pub fn parse_runtime(bytes: &[u8], file: &Path, places: Option<&Places>) -> Result<Runtime, String> {
    parse_runtime_file(bytes, file)?.with(places)
}

/// What the bytes of the runtime file `file` say, already read; the same rules as `read_runtime_file`. The form is
/// read first, then the file is held to that form's keys. `file` is not read: it gives a v2 file its programs' folder.
/// Err is a fixed sentence.
pub fn parse_runtime_file(bytes: &[u8], file: &Path) -> Result<RuntimeFile, String> {
    let value: Value = serde_json::from_slice(bytes).map_err(|_| "the runtime file is not JSON")?;
    let object = value.as_object().ok_or("the runtime file is not an object")?;
    match object.get("form").and_then(Value::as_str) {
        None => Err(NOT_ITS_KEYS.to_string()),
        Some(RUNTIME_FORM) => parse_v1(object),
        Some(RUNTIME_FORM_V2) => parse_v2(object, file),
        Some(_) => Err("the runtime file is of another form".to_string()),
    }
}

/// True when `object` holds exactly `keys`.
fn holds_exactly(object: &Map<String, Value>, keys: &[&str]) -> bool {
    object.len() == keys.len() && keys.iter().all(|key| object.contains_key(*key))
}

/// A file of the first form (ST-6).
fn parse_v1(object: &Map<String, Value>) -> Result<RuntimeFile, String> {
    if !holds_exactly(object, &KEYS) {
        return Err(NOT_ITS_KEYS.to_string());
    }
    let root = object["root"].as_str().map(PathBuf::from).filter(|root| root.is_absolute());
    let root = root.ok_or("the runtime's root is not an absolute path")?;
    let result = match object["result"].as_str() {
        Some("last-line") => ResultForm::LastLine,
        Some("exit-code") => ResultForm::ExitCode,
        _ => return Err("the runtime's result is not last-line or exit-code".to_string()),
    };
    let launcher_options = object["launcher_options"]
        .as_array()
        .and_then(|options| options.iter().map(|option| option.as_str().map(String::from)).collect::<Option<Vec<_>>>())
        .ok_or("the runtime's launcher options are not a list of strings")?;
    let mut files = BTreeMap::new();
    for (name, hash) in object["files"].as_object().ok_or("the runtime's files are not an object")? {
        match hash.as_str() {
            Some(hash) if relative_name(name) && is_sha256_hex(hash) => files.insert(name.clone(), hash.to_string()),
            _ => return Err("the runtime's files hold a bad name or hash".to_string()),
        };
    }
    let launcher = name_of(&object["launcher"]).ok_or(LAUNCHER_NOT_A_NAME)?;
    let driver = name_of(&object["driver"]).ok_or("the runtime's driver is not a relative name")?;
    if !files.contains_key(launcher) || !files.contains_key(driver) {
        return Err("the runtime's launcher or driver is not among its files".to_string());
    }
    Ok(RuntimeFile {
        layout: Layout::V1,
        programs: root,
        result,
        driver: driver.to_string(),
        files,
        libbluray: None,
        launcher: Some(launcher.to_string()),
        launcher_options,
    })
}

/// A file of the second form (MR3-R2), at the path `file`.
fn parse_v2(object: &Map<String, Value>, file: &Path) -> Result<RuntimeFile, String> {
    if !holds_exactly(object, &KEYS_V2) {
        return Err(NOT_ITS_KEYS.to_string());
    }
    if object["result"].as_str() != Some("last-line") {
        return Err("the runtime file's result is not last-line".to_string());
    }
    let driver = object["driver"].as_str().filter(|name| plain_name(name) && name.ends_with(".exe"));
    let driver = driver.ok_or("the runtime file's driver is not one program name")?;
    let files = files_v2(&object["files"]).ok_or("the runtime file's files are not of their form")?;
    if !files.contains_key(driver) {
        return Err("the runtime file's driver is not one of its files".to_string());
    }
    let libbluray = object["libbluray"].as_str().filter(|text| is_version(text));
    let libbluray = libbluray.ok_or("the runtime file's libbluray is not a version")?;
    Ok(RuntimeFile {
        layout: Layout::V2,
        programs: file.parent().unwrap_or(Path::new("")).to_path_buf(),
        result: ResultForm::LastLine,
        driver: driver.to_string(),
        files,
        libbluray: Some(libbluray.to_string()),
        launcher: None,
        launcher_options: Vec::new(),
    })
}

/// A v2 file's `files`: each name one or two plain names, each hash 64 lower-case hex digits. None for anything else.
fn files_v2(value: &Value) -> Option<BTreeMap<String, String>> {
    let entry = |(name, hash): (&String, &Value)| {
        let hash = hash.as_str().filter(|hash| is_sha256_hex(hash))?;
        (relative_name(name) && name.split('/').count() <= 2).then(|| (name.clone(), hash.to_string()))
    };
    value.as_object()?.iter().map(entry).collect()
}

/// True for a version as a v2 file writes it: digits and dots, 1 to `VERSION_MAX` characters.
fn is_version(text: &str) -> bool {
    (1..=VERSION_MAX).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit() || byte == b'.')
}

/// The SHA-256 of `bytes` in lower-case hex (ST-6, T4-4): the form of a runtime file's hashes.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Checks every file of `rt` against its hash; see `check_files_in`.
pub fn check_files(rt: &Runtime) -> Result<(), String> {
    check_files_in(&rt.programs, &rt.files)
}

/// Checks each of `files`, a relative name and its hash, in the folder `programs`: Ok when all are plain, present and
/// equal. Err is the relative name of the first file, in name order, that is missing, not plain or different (ST-6).
/// Each file is hashed with SHA-256 (the `sha2` crate, which the owner allowed in this crate, ST-3) and is read whole
/// into memory, up to 256 MiB. `read_plain` refuses a link only as the last part of a path, so a link in a parent
/// folder of a name is followed; a v1 runtime's root is the owner's own folder. The check and the launcher's start by
/// path are not one atomic step: `run_session` checks after it has the work folder's lock, just before it makes the
/// session folder and starts (A-M3).
pub fn check_files_in(programs: &Path, files: &BTreeMap<String, String>) -> Result<(), String> {
    for (name, hash) in files {
        let read = || read_plain(&joined(programs, name), FILE_MAX_BYTES).ok();
        let same = relative_name(name).then(read).flatten().is_some_and(|bytes| sha256_hex(&bytes) == *hash);
        if !same {
            return Err(name.clone());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::link_file;
    use lazymkv_core::testsupport::{Scratch, ScratchExt};
    use serde_json::json;
    use sha2::{Digest, Sha256};
    use std::fs;

    fn hex(bytes: &[u8]) -> String {
        Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// A made-up runtime under `scratch/root` and the JSON of its file.
    fn made_up(scratch: &Scratch) -> Value {
        scratch.write("root/bin/sbrun", "launcher");
        scratch.write("root/bin/menu_drive", "driver");
        json!({
            "form": RUNTIME_FORM,
            "root": scratch.0.join("root").to_string_lossy(),
            "launcher": "bin/sbrun",
            "result": "exit-code",
            "launcher_options": ["-x", "y"],
            "driver": "bin/menu_drive",
            "files": { "bin/sbrun": hex(b"launcher"), "bin/menu_drive": hex(b"driver") },
        })
    }

    fn read(scratch: &Scratch, value: &Value) -> Result<Runtime, String> {
        let path = scratch.write_path("runtime.json", serde_json::to_vec(value).unwrap());
        read_runtime(&path, None)
    }

    /// The JSON of a good v2 file, the design's example with made-up hashes.
    fn made_up_v2() -> Value {
        json!({
            "form": RUNTIME_FORM_V2,
            "result": "last-line",
            "driver": "menu-drive.exe",
            "libbluray": "1.5.0",
            "files": {
                "menu-drive.exe": hex(b"driver"),
                "java/libbluray-j2se-1.5.0.jar": hex(b"player"),
                "java/libbluray-awt-j2se-1.5.0.jar": hex(b"drawing"),
            },
        })
    }

    /// Made-up places below `scratch`.
    fn made_up_places(scratch: &Scratch) -> Places {
        Places {
            launcher: scratch.0.join("rel").join("bin").join("launch.exe"),
            work: scratch.0.join("work"),
            java_home: scratch.0.join("java"),
        }
    }

    #[test]
    fn a_v2_file_reads_with_its_places() {
        let scratch = Scratch::new("rt-v2-read");
        let path = scratch.write_path("rel/menu-runtime/runtime.json", serde_json::to_vec(&made_up_v2()).unwrap());
        let places = made_up_places(&scratch);
        let rt = read_runtime(&path, Some(&places)).unwrap();
        assert_eq!(rt.layout, Layout::V2);
        assert_eq!(rt.programs, path.parent().unwrap());
        assert_eq!(rt.work, places.work);
        assert_eq!(rt.launcher, places.launcher);
        assert_eq!(rt.java_home, Some(places.java_home));
        assert_eq!(rt.result, ResultForm::LastLine);
        assert_eq!(rt.driver, "menu-drive.exe");
        assert_eq!(rt.libbluray.as_deref(), Some("1.5.0"));
        assert!(rt.launcher_options.is_empty());
        assert_eq!(rt.files.len(), 3);
        let archive = "java/libbluray-j2se-1.5.0.jar";
        assert_eq!(rt.files[archive], hex(b"player"));
        assert_eq!(rt.path_of(archive), rt.programs.join("java").join("libbluray-j2se-1.5.0.jar"));
    }

    #[test]
    fn a_v2_file_without_places_is_refused() {
        let scratch = Scratch::new("rt-v2-places");
        let refused = "the runtime file needs a launcher, a work folder and Java's folder".to_string();
        assert_eq!(read(&scratch, &made_up_v2()), Err(refused));
    }

    #[test]
    fn a_v2_file_is_held_to_its_keys() {
        let scratch = Scratch::new("rt-v2-keys");
        let places = made_up_places(&scratch);
        let file = scratch.0.join("runtime.json");
        let parse = |value: &Value| parse_runtime(&serde_json::to_vec(value).unwrap(), &file, Some(&places));
        let good = made_up_v2();
        assert!(parse(&good).is_ok());
        let mut sixth = good.clone();
        sixth["root"] = json!(scratch.0.to_string_lossy());
        let mut missing = good.clone();
        missing.as_object_mut().unwrap().remove("libbluray");
        let mut result = good.clone();
        result["result"] = json!("exit-code");
        let mut no_exe = good.clone();
        no_exe["driver"] = json!("menu-drive");
        no_exe["files"]["menu-drive"] = json!(hex(b"driver"));
        let mut not_a_file = good.clone();
        not_a_file["driver"] = json!("other.exe");
        let mut three_parts = good.clone();
        three_parts["files"]["java/lib/x.jar"] = json!(hex(b"x"));
        let mut version = good.clone();
        version["libbluray"] = json!("1.5.0-rc");
        for (value, sentence) in [
            (sixth, "the runtime file does not hold exactly its keys"),
            (missing, "the runtime file does not hold exactly its keys"),
            (result, "the runtime file's result is not last-line"),
            (no_exe, "the runtime file's driver is not one program name"),
            (not_a_file, "the runtime file's driver is not one of its files"),
            (three_parts, "the runtime file's files are not of their form"),
            (version, "the runtime file's libbluray is not a version"),
        ] {
            assert_eq!(parse(&value), Err(sentence.to_string()), "{value}");
        }
    }

    #[test]
    fn a_v1_file_reads_as_before() {
        let scratch = Scratch::new("rt-v1");
        let value = made_up(&scratch);
        let root = scratch.0.join("root");
        let rt = read(&scratch, &value).unwrap();
        assert_eq!(rt.layout, Layout::V1);
        assert_eq!((&rt.programs, &rt.work), (&root, &root));
        assert_eq!(rt.launcher, root.join("bin").join("sbrun"));
        assert_eq!((&rt.java_home, &rt.libbluray), (&None, &None));
        let places = made_up_places(&scratch);
        assert_eq!(read_runtime(&scratch.0.join("runtime.json"), Some(&places)), Ok(rt));
    }

    #[test]
    fn a_runtime_file_reads_and_keeps_the_root_as_spelled() {
        let scratch = Scratch::new("rt-read");
        let mut value = made_up(&scratch);
        let spelled = scratch.0.join("root").join(".");
        value["root"] = json!(spelled.to_string_lossy());
        value["result"] = json!("last-line");
        let rt = read(&scratch, &value).unwrap();
        assert_eq!(rt.programs.as_os_str(), spelled.as_os_str());
        assert_eq!(rt.work.as_os_str(), spelled.as_os_str());
        assert_eq!(rt.launcher, spelled.join("bin").join("sbrun"));
        assert_eq!(rt.driver, "bin/menu_drive");
        assert_eq!(rt.result, ResultForm::LastLine);
        assert_eq!(rt.launcher_options, ["-x", "y"]);
        assert_eq!(rt.files.len(), 2);
        assert_eq!(rt.files["bin/sbrun"], hex(b"launcher"));
        assert_eq!(rt.path_of("bin/sbrun"), spelled.join("bin").join("sbrun"));
        assert_eq!(read(&scratch, &made_up(&scratch)).unwrap().result, ResultForm::ExitCode);
    }

    #[test]
    fn an_unknown_key_a_missing_key_or_another_form_is_refused() {
        let scratch = Scratch::new("rt-keys");
        let good = made_up(&scratch);
        assert!(read(&scratch, &good).is_ok());
        let mut other_form = good.clone();
        other_form["form"] = json!("lazymkv menu runtime v9");
        let mut extra = good.clone();
        extra["more"] = json!(1);
        let mut bad_result = good.clone();
        bad_result["result"] = json!("stdout");
        let mut relative_root = good.clone();
        relative_root["root"] = json!("some/where");
        let mut bad_option = good.clone();
        bad_option["launcher_options"] = json!([1]);
        let mut upper_hash = good.clone();
        upper_hash["files"]["bin/sbrun"] = json!(hex(b"launcher").to_uppercase());
        let mut short_hash = good.clone();
        short_hash["files"]["bin/sbrun"] = json!("abc");
        let mut cases = vec![other_form, extra, bad_result, relative_root, bad_option, upper_hash, short_hash];
        for key in ["form", "root", "launcher", "result", "launcher_options", "driver", "files"] {
            let mut missing = good.clone();
            missing.as_object_mut().unwrap().remove(key);
            cases.push(missing);
        }
        cases.push(json!([1, 2]));
        for case in cases {
            assert!(read(&scratch, &case).is_err(), "{case}");
        }
    }

    #[test]
    fn a_launcher_that_is_not_among_the_files_is_refused() {
        let scratch = Scratch::new("rt-among");
        let good = made_up(&scratch);
        let mut launcher = good.clone();
        launcher["launcher"] = json!("bin/other");
        let mut driver = good.clone();
        driver["driver"] = json!("bin/other");
        assert!(read(&scratch, &launcher).is_err());
        assert!(read(&scratch, &driver).is_err());
    }

    #[test]
    fn a_name_with_a_parent_step_or_a_space_is_refused() {
        let scratch = Scratch::new("rt-names");
        let good = made_up(&scratch);
        for name in ["bin/../x", "bin/a b", "/bin/x", "bin//x", "bin/x/", "", "bin\\x", "..", "bin/x."] {
            let mut launcher = good.clone();
            launcher["launcher"] = json!(name);
            launcher["files"][name] = json!(hex(b"launcher"));
            assert!(read(&scratch, &launcher).is_err(), "launcher {name:?}");
            let mut key = good.clone();
            key["files"][name] = json!(hex(b"x"));
            assert!(read(&scratch, &key).is_err(), "key {name:?}");
        }
    }

    #[test]
    fn a_file_over_the_limit_is_refused() {
        let scratch = Scratch::new("rt-big");
        let path = scratch.write_path("runtime.json", vec![b' '; RUNTIME_MAX_BYTES as usize + 1]);
        assert!(read_runtime(&path, None).is_err());
        assert!(read_runtime(&scratch.0.join("absent.json"), None).is_err());
    }

    #[test]
    fn sha256_hex_gives_the_known_digests() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn check_files_passes_then_names_the_file_that_changed() {
        let scratch = Scratch::new("rt-check");
        let rt = read(&scratch, &made_up(&scratch)).unwrap();
        assert_eq!(check_files(&rt), Ok(()));
        fs::write(scratch.0.join("root/bin/menu_drive"), "drivet").unwrap();
        assert_eq!(check_files(&rt), Err("bin/menu_drive".to_string()));
        fs::write(scratch.0.join("root/bin/menu_drive"), "driver").unwrap();
        assert_eq!(check_files(&rt), Ok(()));
        fs::write(scratch.0.join("root/bin/sbrun"), "launchfr").unwrap();
        assert_eq!(check_files(&rt), Err("bin/sbrun".to_string()));
    }

    #[test]
    fn check_files_refuses_a_missing_file_and_a_link() {
        let scratch = Scratch::new("rt-links");
        let rt = read(&scratch, &made_up(&scratch)).unwrap();
        let drive = scratch.0.join("root/bin/menu_drive");
        fs::remove_file(&drive).unwrap();
        assert_eq!(check_files(&rt), Err("bin/menu_drive".to_string()));
        // A link to a file with the right bytes is refused too.
        scratch.write("elsewhere/driver", "driver");
        if link_file(&scratch.0.join("elsewhere/driver"), &drive) {
            assert_eq!(check_files(&rt), Err("bin/menu_drive".to_string()));
            fs::remove_file(&drive).unwrap();
        }
        // A second hard link makes a file not plain.
        fs::write(&drive, "driver").unwrap();
        assert_eq!(check_files(&rt), Ok(()));
        fs::hard_link(&drive, scratch.0.join("elsewhere/second")).unwrap();
        assert_eq!(check_files(&rt), Err("bin/menu_drive".to_string()));
    }
}
