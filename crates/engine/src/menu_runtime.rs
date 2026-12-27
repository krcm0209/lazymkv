//! Where a job's menu runtime comes from (agent mode's menu runtime, step 3): the runtime file that a setting names or
//! that stands beside the engine (MR3-R4, MR3-R5), the places a file of the second form needs with it (MR3-R7,
//! MR3-R8), and the one access entry that lets the container read the release's runtime folder (MR3-R10). The engine
//! runs with raised rights, so everything here looks and checks: neither Java nor the launcher is started, no folder is
//! made, and nothing is changed but that entry. Every `Err` is a reason in fixed words, for a job's line or for the
//! engine's own log.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use lazymkv_core::settings::Settings;
use lazymkv_platform::{add_folder_entry, container_sid, folder_entry_present, Host};
use lazymkv_tools::menu_java::find_menu_java;
use lazymkv_tools::menu_run::places::{path_problem, real_path, PathProblem, PROGRAMS_PATH_MAX, WORK_PATH_MAX};
use lazymkv_tools::menu_run::runtime::{read_runtime_file, Layout, RuntimeFile};

use crate::menu_map::AgentSeam;

/// The name of the container profile a menu is played in; the container's identity follows from it alone (MR3-R10).
pub const MENU_PROFILE: &str = "lazymkv.menu";
/// The launcher beside the engine, by its file stem (MR3-R1).
pub const LAUNCHER_NAME: &str = "lazymkv-menu-launch";
/// The name of the menu work folder, beside HOME (MR3-R1).
pub const MENU_WORK_DIR: &str = "menu-work";

/// No setting names a runtime file and the release's is not there.
const NO_RUNTIME: &str = "no menu runtime was found";
/// The release's runtime folder is a link, or something in it is a link, can be written by the user or cannot be read.
const RELEASE_CHANGEABLE: &str = "the menu runtime beside the engine can be changed without administrator rights";
/// Before the sentence of a runtime file that does not read.
const FILE_NOT_READ: &str = "the menu runtime file cannot be read: ";
/// Between what a path is and `PathProblem`'s sentence.
const NOT_USABLE: &str = "cannot be used:";
/// The three paths that are held to a bound (MR3-R8).
const PROGRAMS_FOLDER: &str = "the menu runtime's folder";
const JAVA_FOLDER: &str = "Java's folder";
const WORK_FOLDER: &str = "the menu work folder";
/// The access entry could not be looked at or added; the error's number follows.
const NOT_OPENED: &str = "the menu runtime's folder could not be opened to the container";
/// The start of the line that the engine's start writes to its own log.
const START_LINE: &str = "agent mode: ";

/// The access entry that lets the container read a runtime folder and run what is in it (MR3-R10).
pub trait RuntimeAccess: Send + Sync {
    /// Whether `folder` has the entry.
    fn present(&self, folder: &Path) -> io::Result<bool>;
    /// Adds the entry to `folder`.
    fn add(&self, folder: &Path) -> io::Result<()>;
}

/// The real entry, for the identity that follows from `MENU_PROFILE`.
pub(crate) struct ContainerAccess;

impl RuntimeAccess for ContainerAccess {
    fn present(&self, folder: &Path) -> io::Result<bool> {
        folder_entry_present(folder, &container_sid(MENU_PROFILE)?)
    }

    fn add(&self, folder: &Path) -> io::Result<()> {
        add_folder_entry(folder, &container_sid(MENU_PROFILE)?)
    }
}

/// The runtime file a job uses.
#[derive(Debug)]
pub(crate) struct FoundRuntime {
    /// Its path, as the setting or the engine's configuration spells it.
    pub file: PathBuf,
    /// Whether `tool_paths.menu_runtime` names it; else it is the release's.
    pub named: bool,
    /// What it says.
    pub parsed: RuntimeFile,
}

/// The runtime file that `tool_paths.menu_runtime` names; a blank setting names none.
fn named_file(settings: &Settings) -> Option<&str> {
    settings.tool_paths.menu_runtime.as_deref().filter(|file| !file.trim().is_empty())
}

/// The runtime file and what it says (rows 5 and 6 of the gate): the one a setting names, taken as given, else the
/// release's, which nobody but an administrator may be able to change (MR3-R4). `Err` holds the row's reason.
pub(crate) fn found_runtime(
    seam: &AgentSeam,
    host: &dyn Host,
    settings: &Settings,
) -> Result<FoundRuntime, String> {
    let (file, named) = match named_file(settings) {
        Some(file) => (PathBuf::from(file), true),
        None => (release_file(seam, host)?, false),
    };
    let parsed = read_runtime_file(&file).map_err(|sentence| format!("{FILE_NOT_READ}{sentence}"))?;
    Ok(FoundRuntime { file, named, parsed })
}

/// The release's runtime file, when it is there and the user can change nothing in its folder.
fn release_file(seam: &AgentSeam, host: &dyn Host) -> Result<PathBuf, &'static str> {
    let file = seam.release_runtime.as_deref().ok_or(NO_RUNTIME)?;
    match fs::symlink_metadata(file) {
        Err(error) if matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => {
            return Err(NO_RUNTIME);
        }
        // Whatever else is wrong with it, the look at its folder or the reading says so.
        _ => {}
    }
    if file.parent().is_none_or(|folder| changeable(host, folder)) {
        return Err(RELEASE_CHANGEABLE);
    }
    Ok(file.to_path_buf())
}

/// Whether the user could change `path` or anything below it: `host` calls it writable, it is a link, which is not
/// followed, since Windows would pass the access entry on through it, or it cannot be looked at.
fn changeable(host: &dyn Host, path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else { return true };
    if meta.is_symlink() || host.user_writable(path) {
        return true;
    }
    if !meta.is_dir() {
        return false;
    }
    let Ok(entries) = fs::read_dir(path) else { return true };
    entries.into_iter().any(|entry| entry.map_or(true, |entry| changeable(host, &entry.path())))
}

/// What the plan file says of a runtime of the second form (MR3-R8, MR3-R9).
pub(crate) struct Places {
    /// The runtime file's real path.
    pub runtime: PathBuf,
    /// The launcher beside the engine.
    pub launcher: PathBuf,
    /// Java's home, a real path.
    pub java_home: PathBuf,
    /// Java's version.
    pub java_version: String,
    /// The menu work folder, which may not be there yet; None when HOME is not known.
    pub menu_work: Option<PathBuf>,
}

/// The places of `found`, a runtime of the second form, with the `launcher` the gate took (rows 8 and 8a): a Java 8 is
/// found, and the three paths are such as the launcher and Java can take. `Err` holds the row's reason.
pub(crate) fn run_places(
    seam: &AgentSeam,
    host: &dyn Host,
    settings: &Settings,
    found: &FoundRuntime,
    launcher: PathBuf,
) -> Result<Places, String> {
    let java = find_menu_java(settings, host, seam.path_var.as_deref(), &*seam.registry);
    let java = java.map_err(|none| none.sentence())?;
    let runtime = real(PROGRAMS_FOLDER, &found.file)?;
    held(PROGRAMS_FOLDER, folder_of(&runtime), PROGRAMS_PATH_MAX)?;
    // Real already, but for the home of a Java that a setting names, which may have come back as it is spelled.
    let java_home = real(JAVA_FOLDER, &java.home)?;
    held(JAVA_FOLDER, &java_home, PROGRAMS_PATH_MAX)?;
    if let Some(work) = &seam.menu_work {
        held(WORK_FOLDER, work, WORK_PATH_MAX)?;
    }
    Ok(Places { runtime, launcher, java_home, java_version: java.version, menu_work: seam.menu_work.clone() })
}

/// The real path of `path`, which is, or is in, `what`.
fn real(what: &str, path: &Path) -> Result<PathBuf, String> {
    real_path(path).map_err(|problem| not_usable(what, problem))
}

/// Holds `path`, which is `what`, to the three rules of `path_problem` with the bound `max`.
fn held(what: &str, path: &Path, max: usize) -> Result<(), String> {
    path_problem(path, max).map_or(Ok(()), |problem| Err(not_usable(what, problem)))
}

fn not_usable(what: &str, problem: PathProblem) -> String {
    format!("{what} {NOT_USABLE} {}", problem.sentence())
}

/// The folder a runtime file is in.
fn folder_of(file: &Path) -> &Path {
    file.parent().unwrap_or(Path::new(""))
}

/// Sees to it that the container can read the release's runtime folder (row 13, MR3-R10): the entry is there, or is
/// added now. The folder of a runtime that a setting names, and of one of the first form, is left alone.
pub(crate) fn open_to_container(seam: &AgentSeam, found: &FoundRuntime) -> Result<(), String> {
    if found.named || found.parsed.layout == Layout::V1 {
        return Ok(());
    }
    let file = real(PROGRAMS_FOLDER, &found.file)?;
    let folder = folder_of(&file);
    let there = seam.access.present(folder).and_then(|there| if there { Ok(()) } else { seam.access.add(folder) });
    there.map_err(|error| format!("{NOT_OPENED} (Windows error {})", error.raw_os_error().unwrap_or(0)))
}

/// Called once, where the engine first has its settings: with the mode on it opens the release's runtime folder to the
/// container (`open_to_container`), so that the first job finds it so. What stands in the way gives one line for the
/// engine's own log and stops nothing: the gate of each job looks again. Nothing is done for a runtime that a setting
/// names.
pub(crate) fn set_access_at_start(
    seam: &AgentSeam,
    host: &dyn Host,
    settings: &Settings,
    log: &mut dyn FnMut(&str),
) {
    if settings.menu_agent_command.is_off() || named_file(settings).is_some() {
        return;
    }
    if let Err(reason) = found_runtime(seam, host, settings).and_then(|found| open_to_container(seam, &found)) {
        log(&format!("{START_LINE}{reason}"));
    }
}

/// What the release and the machine hold, made up, for the tests here and those of `menu_map`.
#[cfg(test)]
pub(crate) mod testparts {
    use super::*;
    use std::sync::{Arc, Mutex};

    use lazymkv_core::testsupport::{Scratch, ScratchExt};
    use lazymkv_platform::{GuardedChild, UserSpawn, UserStartError, UserStarter};
    use lazymkv_tools::menu_java::{HOME_VALUE, JRE_KEY};
    use lazymkv_tools::menu_run::runtime::{RUNTIME_FORM, RUNTIME_FORM_V2};
    use serde_json::json;

    /// The machine word of a virtual machine for 64-bit and for 32-bit x86.
    pub const X64: u16 = 0x8664;
    pub const X86: u16 = 0x014c;

    /// An entry kept in memory, which is there once it was added. It keeps the folder of every call, and a call fails
    /// with its fault when one is set.
    #[derive(Default)]
    pub struct Access {
        pub there: Mutex<bool>,
        pub looks: Mutex<Vec<PathBuf>>,
        pub adds: Mutex<Vec<PathBuf>>,
        pub look_fault: Mutex<Option<io::Error>>,
        pub add_fault: Mutex<Option<io::Error>>,
    }

    impl Access {
        /// How often `present` and `add` were called.
        pub fn calls(&self) -> (usize, usize) {
            (self.looks.lock().unwrap().len(), self.adds.lock().unwrap().len())
        }
    }

    impl RuntimeAccess for Access {
        fn present(&self, folder: &Path) -> io::Result<bool> {
            self.looks.lock().unwrap().push(folder.to_path_buf());
            self.look_fault.lock().unwrap().take().map_or_else(|| Ok(*self.there.lock().unwrap()), Err)
        }

        fn add(&self, folder: &Path) -> io::Result<()> {
            self.adds.lock().unwrap().push(folder.to_path_buf());
            if let Some(fault) = self.add_fault.lock().unwrap().take() {
                return Err(fault);
            }
            *self.there.lock().unwrap() = true;
            Ok(())
        }
    }

    /// A starter that must not be called.
    struct NoStart;

    impl UserStarter for NoStart {
        fn start(&self, _: &UserSpawn) -> Result<Box<dyn GuardedChild>, UserStartError> {
            panic!("nothing is started here");
        }
    }

    /// A seam without a program, a place or a Java, with `access` as its entry.
    pub fn bare_seam(access: &Arc<Access>) -> AgentSeam {
        AgentSeam {
            starter: Arc::new(NoStart),
            home: None,
            runner: None,
            menu: None,
            worker: None,
            launcher: None,
            release_runtime: None,
            menu_work: None,
            path_var: None,
            registry: Arc::new(|_: &str, _: &str| None),
            access: Arc::clone(access) as _,
            lock: Arc::default(),
            env: Arc::new(|_: &str| None),
        }
    }

    /// A runtime file of the first form at `<scratch>/<rel>`. Nothing it names is there: only the runner looks.
    pub fn v1_file(scratch: &Scratch, rel: &str) -> PathBuf {
        let hash = "0".repeat(64);
        let value = json!({
            "form": RUNTIME_FORM, "root": scratch.0.join("root"), "launcher": "launch", "result": "last-line",
            "launcher_options": [], "driver": "drive", "files": {"launch": hash, "drive": hash},
        });
        scratch.write_path(rel, value.to_string())
    }

    /// A runtime of the second form in the folder `<scratch>/<rel>`, with a file that its runtime file does not name;
    /// gives the runtime file.
    pub fn v2_folder(scratch: &Scratch, rel: &str) -> PathBuf {
        let hash = "0".repeat(64);
        let value = json!({
            "form": RUNTIME_FORM_V2, "result": "last-line", "driver": "menu-drive.exe", "libbluray": "1.5.0",
            "files": {"menu-drive.exe": hash, "java/player.jar": hash},
        });
        for name in ["menu-drive.exe", "java/player.jar", "NOTICES.txt"] {
            scratch.write(&format!("{rel}/{name}"), "made up");
        }
        scratch.write_path(&format!("{rel}/runtime.json"), value.to_string())
    }

    /// A release in `<scratch>/<top>`: `bin` and `menu-runtime` side by side. Gives the runtime file as the engine
    /// spells it, by way of `bin`.
    pub fn release(scratch: &Scratch, top: &str) -> PathBuf {
        scratch.write(&format!("{top}/bin/lazymkv-engine"), "program");
        v2_folder(scratch, &format!("{top}/menu-runtime"));
        scratch.0.join(top).join("bin").join("..").join("menu-runtime").join("runtime.json")
    }

    /// A Java home `<scratch>/<name>` that says it is `version`, its virtual machine built for `machine`.
    pub fn java(scratch: &Scratch, name: &str, version: &str, machine: u16) -> PathBuf {
        let mut header = vec![0u8; 0x86];
        header[..2].copy_from_slice(b"MZ");
        header[0x3c] = 0x80;
        header[0x80..0x84].copy_from_slice(b"PE\0\0");
        header[0x84..].copy_from_slice(&machine.to_le_bytes());
        scratch.write(&format!("{name}/bin/server/jvm.dll"), header);
        scratch.write(&format!("{name}/release"), format!("JAVA_VERSION=\"{version}\"\n"));
        scratch.0.join(name)
    }

    /// A registry that holds one Java 8 runtime, installed in `home`.
    pub fn registry_of(home: &Path) -> Arc<dyn Fn(&str, &str) -> Option<String> + Send + Sync> {
        let home = home.to_str().unwrap().to_string();
        Arc::new(move |key: &str, value: &str| (key == JRE_KEY && value == HOME_VALUE).then(|| home.clone()))
    }

    /// Makes a link at `at` to the folder `target`; false where the system refuses it (a Windows account without the
    /// right).
    pub fn link_dir(target: &Path, at: &Path) -> bool {
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(target, at);
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_dir(target, at);
        made.is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::testparts::*;
    use super::*;
    use std::sync::Arc;

    use lazymkv_core::settings::AgentCommandSetting;
    use lazymkv_core::testsupport::{Scratch, ScratchExt};
    use lazymkv_platform::fakes::FakeHost;
    use serde_json::json;

    use crate::testkit::Harness;

    const CHANGEABLE: &str = "the menu runtime beside the engine can be changed without administrator rights";
    const NONE: &str = "no menu runtime was found";

    fn host() -> FakeHost {
        FakeHost::new("2026-12-27", 1_800_000_000)
    }

    /// Settings with the mode on, which name `runtime` when it is given.
    fn on(runtime: Option<&Path>) -> Settings {
        let mut settings = Settings {
            menu_agent_command: AgentCommandSetting::One(vec!["agent".to_string()]),
            ..Settings::default()
        };
        settings.tool_paths.menu_runtime = runtime.map(|file| file.to_str().unwrap().to_string());
        settings
    }

    /// `found_runtime`'s reason for a seam whose release's runtime file is `file`.
    fn refused(file: &Path, host: &FakeHost) -> Option<String> {
        let seam = AgentSeam { release_runtime: Some(file.to_path_buf()), ..bare_seam(&Arc::default()) };
        found_runtime(&seam, host, &on(None)).err()
    }

    #[test]
    fn a_release_runtime_the_user_can_write_is_refused() {
        let scratch = Scratch::new("menu-runtime-writable");
        let file = release(&scratch, "release");
        let folder = file.parent().unwrap().to_path_buf();
        assert_eq!(refused(&file, &host()), None, "a tree that only an administrator can write is taken");
        let places = ["", "runtime.json", "menu-drive.exe", "java", "java/player.jar", "NOTICES.txt"];
        for place in places {
            let host = host();
            // The folder itself is spelled without a separator at its end.
            host.set_writable(&if place.is_empty() { folder.clone() } else { folder.join(place) });
            assert_eq!(refused(&file, &host).as_deref(), Some(CHANGEABLE), "{place:?}");
        }
        // What lies above the folder is not looked at (MR3-R4).
        let above = host();
        above.set_writable(&scratch.0.join("release"));
        assert_eq!(refused(&file, &above), None);
        // A link at any depth, to a folder or to nothing, and the folder itself.
        scratch.write("elsewhere/other.jar", "made up");
        for (at, target) in [("extra", "elsewhere"), ("java/extra", "elsewhere"), ("extra", "nothing")] {
            let at = folder.join(at);
            if link_dir(&scratch.0.join(target), &at) {
                assert_eq!(refused(&file, &host()).as_deref(), Some(CHANGEABLE), "{at:?} to {target}");
                fs::remove_file(&at).or_else(|_| fs::remove_dir(&at)).unwrap();
            }
        }
        assert_eq!(refused(&file, &host()), None, "no link is left");
        scratch.write("linked/bin/lazymkv-engine", "program");
        if link_dir(&folder, &scratch.0.join("linked").join("menu-runtime")) {
            let file = scratch.0.join("linked").join("menu-runtime").join("runtime.json");
            assert!(file.is_file());
            assert_eq!(refused(&file, &host()).as_deref(), Some(CHANGEABLE), "the folder itself");
        }
    }

    /// A folder that the engine cannot list counts as one that can be changed. A user who may read everything lists it
    /// all the same, and then there is nothing to test.
    #[cfg(unix)]
    #[test]
    fn a_folder_of_the_release_that_cannot_be_listed_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let scratch = Scratch::new("menu-runtime-unlisted");
        let file = release(&scratch, "release");
        let java = file.with_file_name("java");
        fs::set_permissions(&java, fs::Permissions::from_mode(0)).unwrap();
        let (listed, reason) = (fs::read_dir(&java).is_ok(), refused(&file, &host()));
        fs::set_permissions(&java, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(reason.as_deref(), (!listed).then_some(CHANGEABLE));
    }

    #[test]
    fn no_file_and_no_folder_are_no_runtime() {
        let scratch = Scratch::new("menu-runtime-none");
        assert_eq!(found_runtime(&bare_seam(&Arc::default()), &host(), &on(None)).unwrap_err(), NONE);
        assert_eq!(refused(&scratch.0.join("menu-runtime").join("runtime.json"), &host()).as_deref(), Some(NONE));
        let file = release(&scratch, "release");
        fs::remove_file(&file).unwrap();
        assert_eq!(refused(&file, &host()).as_deref(), Some(NONE));
        scratch.write("flat/menu-runtime", "a file where the folder goes");
        let below = scratch.0.join("flat").join("menu-runtime").join("runtime.json");
        assert_eq!(refused(&below, &host()).as_deref(), Some(NONE));
    }

    #[test]
    fn a_runtime_file_that_does_not_read_gives_its_own_sentence() {
        let scratch = Scratch::new("menu-runtime-unread");
        let file = release(&scratch, "release");
        fs::write(&file, "{").unwrap();
        let line = "the menu runtime file cannot be read: the runtime file is not JSON";
        assert_eq!(refused(&file, &host()).as_deref(), Some(line));
        let missing = found_runtime(&bare_seam(&Arc::default()), &host(), &on(Some(&scratch.0.join("missing.json"))));
        assert_eq!(missing.unwrap_err(), "the menu runtime file cannot be read: the runtime file cannot be read");
    }

    #[test]
    fn a_named_runtime_wins_over_the_releases() {
        let scratch = Scratch::new("menu-runtime-named");
        let file = release(&scratch, "release");
        let seam = AgentSeam { release_runtime: Some(file.clone()), ..bare_seam(&Arc::default()) };
        // It is taken as given, so nobody asks who can write it (MR3-R4).
        let named = v1_file(&scratch, "own/runtime.json");
        let writable = host();
        writable.set_writable(&named);
        writable.set_writable(named.parent().unwrap());
        let found = found_runtime(&seam, &writable, &on(Some(&named))).unwrap();
        assert_eq!((&found.file, found.named, found.parsed.layout), (&named, true, Layout::V1));
        let named = v2_folder(&scratch, "own-v2");
        let found = found_runtime(&seam, &host(), &on(Some(&named))).unwrap();
        assert_eq!((&found.file, found.named, found.parsed.layout), (&named, true, Layout::V2));
        // A blank setting names nothing.
        for settings in [on(None), on(Some(Path::new(" ")))] {
            let found = found_runtime(&seam, &host(), &settings).unwrap();
            assert_eq!((&found.file, found.named, found.parsed.layout), (&file, false, Layout::V2));
        }
    }

    /// Such a Java home is one that `find_menu_java` gives back as a setting spells it.
    #[test]
    fn a_folder_without_a_real_path_cannot_be_used() {
        let missing = Scratch::new("menu-runtime-unreal").0.join("missing");
        assert_eq!(real(JAVA_FOLDER, &missing).unwrap_err(), "Java's folder cannot be used: its path cannot be read");
    }

    /// Both folders are held to 200 characters of their real path. Not on Windows, where a path of that length and what
    /// is below it pass the length that Windows takes without a prefix.
    #[cfg(unix)]
    #[test]
    fn the_programs_folder_and_javas_home_are_held_to_their_bound() {
        let scratch = Scratch::new("menu-runtime-bound");
        let base = real_path(&scratch.0).unwrap().to_str().unwrap().len();
        // A folder whose real path has `length` characters.
        let name = |length: usize| "n".repeat(length - base - 1);
        let reason = |file: PathBuf, home: PathBuf| {
            let seam = AgentSeam { registry: registry_of(&home), ..bare_seam(&Arc::default()) };
            let settings = on(Some(&file));
            let found = found_runtime(&seam, &host(), &settings).unwrap();
            run_places(&seam, &host(), &settings, &found, PathBuf::from("launcher")).err()
        };
        let (near, over) = (name(200), name(201));
        let (file, home) = (v2_folder(&scratch, "own"), java(&scratch, "java", "1.8.0_471", X64));
        assert_eq!(reason(v2_folder(&scratch, &near), home.clone()), None);
        assert_eq!(reason(v2_folder(&scratch, &over), home).as_deref(),
                   Some("the menu runtime's folder cannot be used: its path is too long"));
        assert_eq!(reason(file.clone(), java(&scratch, &near, "1.8.0_471", X64)), None);
        assert_eq!(reason(file, java(&scratch, &over, "1.8.0_471", X64)).as_deref(),
                   Some("Java's folder cannot be used: its path is too long"));
    }

    /// `set_access_at_start` for a seam whose release's runtime file is `file`: its log lines, and how often the entry
    /// was looked at and added.
    fn at_start(file: &Path, settings: &Settings, access: Access) -> (Vec<String>, (usize, usize)) {
        let access = Arc::new(access);
        let seam = AgentSeam { release_runtime: Some(file.to_path_buf()), ..bare_seam(&access) };
        let mut lines = Vec::new();
        set_access_at_start(&seam, &host(), settings, &mut |line| lines.push(line.to_string()));
        (lines, access.calls())
    }

    #[test]
    fn the_start_adds_the_entry_only_for_the_releases_v2_file_with_the_mode_on() {
        let scratch = Scratch::new("menu-runtime-start");
        let file = release(&scratch, "release");
        assert_eq!(at_start(&file, &on(None), Access::default()), (Vec::new(), (1, 1)));
        let there = Access { there: true.into(), ..Access::default() };
        assert_eq!(at_start(&file, &on(None), there), (Vec::new(), (1, 0)));
        assert_eq!(at_start(&file, &Settings::default(), Access::default()), (Vec::new(), (0, 0)), "the mode is off");
        let named = v2_folder(&scratch, "own");
        assert_eq!(at_start(&file, &on(Some(&named)), Access::default()), (Vec::new(), (0, 0)), "a named runtime");
        let missing = scratch.0.join("missing.json");
        assert_eq!(at_start(&file, &on(Some(&missing)), Access::default()), (Vec::new(), (0, 0)), "a named runtime");
        let v1 = v1_file(&scratch, "v1/menu-runtime/runtime.json");
        assert_eq!(at_start(&v1, &on(None), Access::default()), (Vec::new(), (0, 0)), "the first form");
    }

    #[test]
    fn a_start_that_cannot_set_the_entry_says_so_in_one_line() {
        let scratch = Scratch::new("menu-runtime-start-fails");
        let file = release(&scratch, "release");
        let numbered = |number: i32| Some(io::Error::from_raw_os_error(number)).into();
        let closed = |number: i32| {
            let reason = "the menu runtime's folder could not be opened to the container";
            vec![format!("agent mode: {reason} (Windows error {number})")]
        };
        let refused_add = Access { add_fault: numbered(5), ..Access::default() };
        assert_eq!(at_start(&file, &on(None), refused_add), (closed(5), (1, 1)));
        let refused_look = Access { look_fault: numbered(1336), ..Access::default() };
        assert_eq!(at_start(&file, &on(None), refused_look), (closed(1336), (1, 0)));
        let unnumbered = Some(io::ErrorKind::Unsupported.into()).into();
        assert_eq!(at_start(&file, &on(None), Access { look_fault: unnumbered, ..Access::default() }),
                   (closed(0), (1, 0)));
        // The checks of the runtime come first.
        let missing = scratch.0.join("missing").join("runtime.json");
        assert_eq!(at_start(&missing, &on(None), Access::default()), (vec![format!("agent mode: {NONE}")], (0, 0)));
        if link_dir(&scratch.0, &file.with_file_name("extra")) {
            let line = format!("agent mode: {CHANGEABLE}");
            assert_eq!(at_start(&file, &on(None), Access::default()), (vec![line], (0, 0)));
        }
    }

    #[test]
    fn the_engine_sets_the_entry_when_it_starts_with_the_mode_on() {
        let scratch = Scratch::new("menu-runtime-engine");
        let access = Arc::new(Access::default());
        let seam = AgentSeam { release_runtime: Some(release(&scratch, "release")), ..bare_seam(&access) };
        // With the mode off the start sets nothing (the function itself returns at once, as the test above shows).
        let off = Harness::new_scripted(Vec::new(), json!({}));
        off.set_agent_seam(seam.clone());
        off.restart();
        off.settle();
        assert_eq!(access.calls(), (0, 0));
        // This harness's first start has no release's runtime, which its log says.
        let on = Harness::new_scripted(Vec::new(), json!({"menu_agent_command": ["agent"]}));
        on.wait("the line of the first start", |on| on.engine_log().contains("agent mode: no menu runtime was found"));
        on.set_agent_seam(seam);
        on.restart();
        on.wait("the entry", |_| access.calls() == (1, 1));
        let folder = scratch.0.join("release").join("menu-runtime");
        assert_eq!(fs::canonicalize(&access.adds.lock().unwrap()[0]).unwrap(), fs::canonicalize(folder).unwrap());
        assert_eq!(on.engine_log().matches("agent mode: ").count(), 1, "{}", on.engine_log());
    }
}
