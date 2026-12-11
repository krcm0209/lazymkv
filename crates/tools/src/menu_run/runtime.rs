//! The runtime file (ST-6): the JSON file that names where the contained runtime is, its launcher and its driver,
//! and the SHA-256 of every file of it, and the check of those files. The runtime is the owner's own build, so lazymkv
//! only checks that the files are still the ones the file names before it starts the launcher. No error text holds a
//! path of the machine: an error is a fixed sentence or the relative name of a file.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use lazymkv_platform::{read_plain, PLAIN_MORE_THAN_ONE_LINK, PLAIN_NOT_A_PLAIN_FILE, PLAIN_TOO_LARGE};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::plain_name;

/// The `form` a runtime file must carry (ST-6).
pub const RUNTIME_FORM: &str = "lazymkv menu runtime v1";
/// The most bytes of a runtime file that are read: 1 MiB (ST-6).
const RUNTIME_MAX_BYTES: u64 = 1024 * 1024;
/// The most bytes of one runtime file that are read for its hash: 256 MiB (ST-6).
const FILE_MAX_BYTES: u64 = 256 * 1024 * 1024;

/// Where the launcher puts the session's result (ST-6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultForm {
    /// The launcher prints a last line `SBRUN rc=...` on standard output (the Windows launcher).
    LastLine,
    /// The launcher's own exit code is the result.
    ExitCode,
}

/// A runtime file as read (ST-6). `root` is kept as spelled; `launcher`, `driver` and the keys of `files` are
/// relative names with `/` between their parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Runtime {
    /// The absolute folder the runtime is in, exactly as the file spells it. Never canonicalized.
    pub root: PathBuf,
    /// The launcher's relative name.
    pub launcher: PathBuf,
    /// How the launcher reports the result.
    pub result: ResultForm,
    /// The options the launcher gets before the driver.
    pub launcher_options: Vec<String>,
    /// The driver's relative name.
    pub driver: PathBuf,
    /// The SHA-256 of every file, in lower-case hex, by relative name.
    pub files: BTreeMap<String, String>,
}

impl Runtime {
    /// `relative`, a name with `/` between its parts, joined to `root` part by part with the platform's separator
    /// (ST-6). Nothing is canonicalized, so the path is fit to give to a process.
    pub fn path_of(&self, relative: &Path) -> PathBuf {
        relative.to_string_lossy().split('/').fold(self.root.clone(), |path, part| path.join(part))
    }
}

/// The keys a runtime file holds, and no others.
const KEYS: [&str; 7] = ["form", "root", "launcher", "result", "launcher_options", "driver", "files"];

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

/// The runtime file at `path`. Err is a fixed sentence (ST-6).
pub fn read_runtime(path: &Path) -> Result<Runtime, String> {
    parse_runtime(&read_runtime_bytes(path)?)
}

/// The bytes of the runtime file at `path`, read as `read_runtime` reads them: a plain file with one link of at most
/// 1 MiB. Err is a fixed sentence (ST-6, T5-3).
pub fn read_runtime_bytes(path: &Path) -> Result<Vec<u8>, String> {
    read_plain(path, RUNTIME_MAX_BYTES).map_err(|error| read_words(&error).to_string())
}

/// The runtime the bytes of a runtime file hold, already read; the same rules as `read_runtime`. Err is a fixed
/// sentence (ST-6, T5-3).
pub fn parse_runtime(bytes: &[u8]) -> Result<Runtime, String> {
    let value: Value = serde_json::from_slice(bytes).map_err(|_| "the runtime file is not JSON")?;
    let object = value.as_object().ok_or("the runtime file is not an object")?;
    if object.len() != KEYS.len() || KEYS.iter().any(|key| !object.contains_key(*key)) {
        return Err("the runtime file does not hold exactly its keys".to_string());
    }
    if object["form"].as_str() != Some(RUNTIME_FORM) {
        return Err("the runtime file is of another form".to_string());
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
    let launcher = name_of(&object["launcher"]).ok_or("the runtime's launcher is not a relative name")?;
    let driver = name_of(&object["driver"]).ok_or("the runtime's driver is not a relative name")?;
    if !files.contains_key(launcher) || !files.contains_key(driver) {
        return Err("the runtime's launcher or driver is not among its files".to_string());
    }
    Ok(Runtime {
        root,
        launcher: PathBuf::from(launcher),
        result,
        launcher_options,
        driver: PathBuf::from(driver),
        files,
    })
}

/// The SHA-256 of `bytes` in lower-case hex (ST-6, T4-4): the form of a runtime file's hashes.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Checks every file of `rt` against its hash: Ok when all are plain, present and equal. Err is the relative name of
/// the first file, in name order, that is missing, not plain or different (ST-6). Each file is hashed with SHA-256
/// (the `sha2` crate, which the owner allowed in this crate, ST-3) and is read whole into memory, up to 256 MiB.
/// `read_plain` refuses a link only as the last part of a path, so a link in a parent folder of a name is followed;
/// the runtime's root is the owner's own folder. The check and the launcher's start by path are not one atomic step:
/// `run_session` checks after it has the root's lock, just before it makes the session folder and starts (A-M3).
pub fn check_files(rt: &Runtime) -> Result<(), String> {
    for (name, hash) in &rt.files {
        let read = || read_plain(&rt.path_of(Path::new(name)), FILE_MAX_BYTES).ok();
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
        read_runtime(&path)
    }

    #[test]
    fn a_runtime_file_reads_and_keeps_the_root_as_spelled() {
        let scratch = Scratch::new("rt-read");
        let mut value = made_up(&scratch);
        let spelled = scratch.0.join("root").join(".");
        value["root"] = json!(spelled.to_string_lossy());
        value["result"] = json!("last-line");
        let rt = read(&scratch, &value).unwrap();
        assert_eq!(rt.root.as_os_str(), spelled.as_os_str());
        assert_eq!(rt.launcher, PathBuf::from("bin/sbrun"));
        assert_eq!(rt.driver, PathBuf::from("bin/menu_drive"));
        assert_eq!(rt.result, ResultForm::LastLine);
        assert_eq!(rt.launcher_options, ["-x", "y"]);
        assert_eq!(rt.files.len(), 2);
        assert_eq!(rt.files["bin/sbrun"], hex(b"launcher"));
        assert_eq!(rt.path_of(&rt.launcher), spelled.join("bin").join("sbrun"));
        assert_eq!(read(&scratch, &made_up(&scratch)).unwrap().result, ResultForm::ExitCode);
    }

    #[test]
    fn an_unknown_key_a_missing_key_or_another_form_is_refused() {
        let scratch = Scratch::new("rt-keys");
        let good = made_up(&scratch);
        assert!(read(&scratch, &good).is_ok());
        let mut other_form = good.clone();
        other_form["form"] = json!("lazymkv menu runtime v2");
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
        assert!(read_runtime(&path).is_err());
        assert!(read_runtime(&scratch.0.join("absent.json")).is_err());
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
