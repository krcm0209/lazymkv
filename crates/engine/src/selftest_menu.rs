//! The self-test's four rows about agent mode's menu runtime (MR3-R21): `menu_runtime`, `menu_launcher`,
//! `menu_access` and `menu_java`. They say what a job's gate would find of the runtime, the launcher, the access entry,
//! Java and the three folders. The other three programs of the gate's row 7 (the runner, `lazymkv-menu` and the text
//! recognition worker) stay outside. The rows only read: no program is started, no access entry is added and nothing is
//! changed.

use lazymkv_core::check_text::CheckCode;
use lazymkv_core::ipc::SelfTestCheck;
use lazymkv_core::settings::Settings;
use lazymkv_platform::Host;
use lazymkv_tools::menu_java::find_menu_java;
use lazymkv_tools::menu_run::runtime::{check_files_in, Layout};
use lazymkv_tools::Found;
use std::io;
use std::path::Path;

use crate::menu_map::{beside, AgentSeam, NO_HOME};
use crate::menu_runtime::{
    folder_of, found_runtime, held_java_home, held_runtime, held_work_folder, FoundRuntime, LAUNCHER_NAME, NO_RUNTIME,
};
use crate::selftest::{check, found_text};

/// The four rows' names, in their order.
pub(crate) const MENU_CHECKS: [&str; 4] = [RUNTIME, LAUNCHER, ACCESS, JAVA];
const RUNTIME: &str = "menu_runtime";
const LAUNCHER: &str = "menu_launcher";
const ACCESS: &str = "menu_access";
const JAVA: &str = "menu_java";

/// Before every row's detail while the mode is off.
const MODE_OFF: &str = "agent mode is off; ";
/// The runtime file was found and each of its files has its hash.
const FILES_UNCHANGED: &str = "found, files unchanged";
/// A file of the runtime is missing, is not plain or has another hash.
const FILES_CHANGED: &str = "the runtime's files changed";
/// The launcher stands where the gate takes it from.
const LAUNCHER_BESIDE: &str = "beside the engine";
/// A runtime file of the first form names its own launcher and Java, and needs no entry.
const FIRST_FORM: &str = "not needed by a runtime file of the first form";
/// The folder of a runtime that a setting names is the owner's own.
const NAMED_NOT_SET: &str = "not set by lazymkv for a runtime named in settings";
const ENTRY_THERE: &str = "the entry is there";
const ENTRY_MISSING: &str = "missing; with the mode on, the next job or the engine's start sets it";
/// Off Windows there is no access entry.
const ENTRY_NOT_CHECKED: &str = "not checked on this system";

/// The four rows for `settings`, `Ok` or `Failed`. With the mode off each passes with `ModeOff`, and its detail says so
/// before what was found.
pub(crate) fn menu_checks(seam: &AgentSeam, host: &dyn Host, settings: &Settings) -> [SelfTestCheck; 4] {
    let checks = match found_runtime(seam, host, settings) {
        Ok(found) => [
            runtime_check(&found),
            launcher_check(seam, host, &found),
            access_check(seam, &found),
            java_check(seam, host, settings, &found),
        ],
        Err(reason) => MENU_CHECKS.map(|name| {
            let detail = if name == RUNTIME { reason.as_str() } else { NO_RUNTIME };
            check(name, CheckCode::Failed, detail.to_string())
        }),
    };
    if !settings.menu_agent_command.is_off() {
        return checks;
    }
    checks.map(|row| {
        let detail = format!("{MODE_OFF}{}", row.detail);
        SelfTestCheck { ok: true, code: CheckCode::ModeOff, detail, ..row }
    })
}

/// The runtime file that was found, whether its files have their hashes and whether its folder can be handed on.
fn runtime_check(found: &FoundRuntime) -> SelfTestCheck {
    let unchanged = |folder: &Path| {
        check_files_in(folder, &found.parsed.files).map_err(|_| FILES_CHANGED.to_string())
    };
    let held = match found.parsed.layout {
        // The folder the runner takes the files from: a file of the first form names it, and no rule holds it.
        Layout::V1 => unchanged(&found.parsed.programs),
        Layout::V2 => found.real.clone().and_then(|file| unchanged(folder_of(&file))).and_then(|()| {
            held_runtime(found).map(drop)
        }),
    };
    let (code, detail) = match held {
        Ok(()) => (CheckCode::Ok, FILES_UNCHANGED.to_string()),
        Err(reason) => (CheckCode::Failed, reason),
    };
    let source = if found.named { Found::Settings } else { Found::Resources };
    SelfTestCheck {
        path: Some(found.file.display().to_string()),
        found: found_text(source),
        ..check(RUNTIME, code, detail)
    }
}

/// The launcher beside the engine, held to the gate's rule, and the menu work folder it is given. What refuses agent
/// mode on this PC comes first, since then no launcher helps, and neither does a runtime file of the first form.
fn launcher_check(seam: &AgentSeam, host: &dyn Host, found: &FoundRuntime) -> SelfTestCheck {
    if let Some(reason) = seam.refused {
        return check(LAUNCHER, CheckCode::Failed, reason.to_string());
    }
    if found.parsed.layout == Layout::V1 {
        return check(LAUNCHER, CheckCode::Ok, FIRST_FORM.to_string());
    }
    let path = match beside(host, LAUNCHER_NAME, seam.launcher.as_deref()) {
        Ok(path) => path,
        Err(reason) => return check(LAUNCHER, CheckCode::Failed, reason),
    };
    let work = seam.menu_work.as_deref().ok_or_else(|| NO_HOME.to_string()).and_then(held_work_folder);
    let (code, detail) = match work {
        Ok(()) => (CheckCode::Ok, LAUNCHER_BESIDE.to_string()),
        Err(reason) => (CheckCode::Failed, reason),
    };
    SelfTestCheck { path: Some(path.display().to_string()), ..check(LAUNCHER, code, detail) }
}

/// The access entry on the folder of the release's runtime, looked at and never added.
fn access_check(seam: &AgentSeam, found: &FoundRuntime) -> SelfTestCheck {
    let row = |code, detail: &str| check(ACCESS, code, detail.to_string());
    if found.named {
        return row(CheckCode::Ok, NAMED_NOT_SET);
    }
    if found.parsed.layout == Layout::V1 {
        return row(CheckCode::Ok, FIRST_FORM);
    }
    let file = match &found.real {
        Ok(file) => file,
        Err(reason) => return row(CheckCode::Failed, reason),
    };
    match seam.access.present(folder_of(file)) {
        Ok(true) => row(CheckCode::Ok, ENTRY_THERE),
        Ok(false) => row(CheckCode::Failed, ENTRY_MISSING),
        Err(error) if error.kind() == io::ErrorKind::Unsupported => row(CheckCode::Ok, ENTRY_NOT_CHECKED),
        Err(error) => {
            let code = error.raw_os_error().unwrap_or(0);
            row(CheckCode::Failed, &format!("cannot be read (Windows error {code})"))
        }
    }
}

/// The Java 8 that would play the menus, with its home and version.
fn java_check(seam: &AgentSeam, host: &dyn Host, settings: &Settings, found: &FoundRuntime) -> SelfTestCheck {
    if found.parsed.layout == Layout::V1 {
        return check(JAVA, CheckCode::Ok, FIRST_FORM.to_string());
    }
    let java = match find_menu_java(settings, host, seam.path_var.as_deref(), &*seam.registry) {
        Ok(java) => java,
        Err(none) => return check(JAVA, CheckCode::Failed, none.sentence()),
    };
    let (code, detail) = match held_java_home(&java.home) {
        Ok(_) => (CheckCode::Ok, format!("Java {}", java.version)),
        Err(reason) => (CheckCode::Failed, reason),
    };
    SelfTestCheck {
        path: Some(java.home.display().to_string()),
        version: Some(java.version),
        ..check(JAVA, code, detail)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use lazymkv_core::check_text::CheckCode;
    use lazymkv_core::ipc::SelfTest;
    use lazymkv_core::job::Tool;
    use lazymkv_core::settings::AgentCommandSetting;
    use lazymkv_core::testsupport::{Scratch, ScratchExt};
    use lazymkv_platform::fakes::FakeHost;
    use lazymkv_platform::{GuardedChild, ProcessGuard, Spawn};
    use lazymkv_tools::menu_run::places::real_path;
    use lazymkv_tools::menu_run::runtime::{sha256_hex, RUNTIME_FORM, RUNTIME_FORM_V2};
    use lazymkv_tools::CancelToken;
    use serde_json::json;

    use crate::menu_map::PROTECTED;
    use crate::menu_runtime::testparts::{bare_seam, java, registry_of, release, v1_file, Access, X64};
    use crate::selftest::tests::fake_env;
    use crate::selftest::{check, CheckEnv};

    /// A guard that counts the programs it is asked to start, and starts none.
    #[derive(Default)]
    struct CountedStarts(AtomicUsize);

    impl ProcessGuard for CountedStarts {
        fn spawn(&self, _: &Spawn) -> io::Result<Box<dyn GuardedChild>> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Err(io::ErrorKind::Unsupported.into())
        }
    }

    /// A release tree that the four rows of agent mode pass: a runtime of the second form whose files have the hashes
    /// its file says, the launcher beside the engine, a Java 8 in the registry and the access entry in place.
    struct Release {
        scratch: Scratch,
        /// The release's runtime file, as the engine spells it.
        file: PathBuf,
        launcher: PathBuf,
        /// Java's home, a real path.
        java_home: PathBuf,
        access: Arc<Access>,
        seam: AgentSeam,
        starts: Arc<CountedStarts>,
    }

    /// A release tree in `<scratch>/<top>` whose files have the hashes its runtime file says; gives the runtime file
    /// as the engine spells it.
    fn hashed_release(scratch: &Scratch, top: &str) -> PathBuf {
        let file = release(scratch, top);
        let hash = sha256_hex(b"made up");
        let value = json!({
            "form": RUNTIME_FORM_V2, "result": "last-line", "driver": "menu-drive.exe", "libbluray": "1.5.0",
            "files": {"menu-drive.exe": hash, "java/player.jar": hash},
        });
        fs::write(&file, value.to_string()).unwrap();
        file
    }

    impl Release {
        fn new(name: &str) -> Release {
            let scratch = Scratch::new(name);
            let file = hashed_release(&scratch, "release");
            let launcher = scratch.write_path("release/bin/lazymkv-menu-launch", "program");
            let home = java(&scratch, "java", "1.8.0_471", X64);
            let access = Arc::new(Access::default());
            *access.there.lock().unwrap() = true;
            let seam = AgentSeam {
                release_runtime: Some(file.clone()),
                launcher: Some(launcher.clone()),
                // Only its spelling is looked at.
                menu_work: Some(PathBuf::from("/made-up/menu-work")),
                registry: registry_of(&home),
                ..bare_seam(&access)
            };
            let java_home = real_path(&home).unwrap();
            Release { scratch, file, launcher, java_home, access, seam, starts: Arc::default() }
        }

        /// What the self-test runs with on `host`.
        fn env(&self, host: Arc<dyn Host>) -> CheckEnv {
            CheckEnv {
                host,
                processes: Arc::clone(&self.starts) as _,
                agent: self.seam.clone(),
                ..fake_env(&self.scratch.0)
            }
        }

        /// The four rows of a self-test on `host` with `settings`.
        fn rows_on(&self, host: FakeHost, settings: &Settings) -> Vec<SelfTestCheck> {
            menu_rows(&self.env(Arc::new(host)), settings)
        }

        fn rows(&self, settings: &Settings) -> Vec<SelfTestCheck> {
            self.rows_on(host(), settings)
        }
    }

    fn menu_rows(env: &CheckEnv, settings: &Settings) -> Vec<SelfTestCheck> {
        let mut checks = env.selftest(settings, false, &|| {}, &[], &SelfTest::default()).checks;
        checks.retain(|row| MENU_CHECKS.contains(&row.name.as_str()));
        checks
    }

    fn host() -> FakeHost {
        FakeHost::new("2026-12-27", 1_800_000_000)
    }

    fn mode_on() -> Settings {
        let command = AgentCommandSetting::One(vec!["agent".to_string()]);
        Settings { menu_agent_command: command, ..Settings::default() }
    }

    /// `settings`, which now names `file` as its runtime.
    fn naming(mut settings: Settings, file: &Path) -> Settings {
        settings.tool_paths.menu_runtime = Some(file.display().to_string());
        settings
    }

    /// Each row's `ok` and detail. Its word is `ModeOff` or `Ok` where it passed and `Failed` where it did not.
    fn said(rows: &[SelfTestCheck]) -> Vec<(bool, &str)> {
        for row in rows {
            let word = match (row.ok, row.detail.starts_with("agent mode is off; ")) {
                (true, true) => CheckCode::ModeOff,
                (true, false) => CheckCode::Ok,
                (false, _) => CheckCode::Failed,
            };
            assert_eq!(row.code, word, "{}: {}", row.name, row.detail);
        }
        rows.iter().map(|row| (row.ok, row.detail.as_str())).collect()
    }

    fn shown(path: &Path) -> Option<String> {
        Some(path.display().to_string())
    }

    const MISSING: &str = "missing; with the mode on, the next job or the engine's start sets it";
    const FIRST_FORM: &str = "not needed by a runtime file of the first form";

    #[test]
    fn the_four_rows_pass_for_a_release_tree_with_the_mode_on() {
        let release = Release::new("selftest-menu-on");
        let rows = release.rows(&mode_on());
        let row = |name: &str, detail: &str| check(name, CheckCode::Ok, detail.to_string());
        let runtime = SelfTestCheck {
            path: shown(&release.file),
            found: Some("resources".to_string()),
            ..row("menu_runtime", "found, files unchanged")
        };
        let launcher = SelfTestCheck { path: shown(&release.launcher), ..row("menu_launcher", "beside the engine") };
        let java = SelfTestCheck {
            path: shown(&release.java_home),
            version: Some("1.8.0_471".to_string()),
            ..row("menu_java", "Java 1.8.0_471")
        };
        assert_eq!(rows, [runtime, launcher, row("menu_access", "the entry is there"), java]);
        let folder = real_path(&release.scratch.0.join("release").join("menu-runtime")).unwrap();
        assert_eq!(*release.access.looks.lock().unwrap(), [folder]);
    }

    #[test]
    fn the_four_rows_pass_with_the_mode_off_and_say_what_they_found() {
        let release = Release::new("selftest-menu-off");
        let on = release.rows(&mode_on());
        *release.access.there.lock().unwrap() = false;
        let off = release.rows(&Settings::default());
        let missing = format!("agent mode is off; {MISSING}");
        assert_eq!(said(&off), [
            (true, "agent mode is off; found, files unchanged"),
            (true, "agent mode is off; beside the engine"),
            (true, missing.as_str()),
            (true, "agent mode is off; Java 1.8.0_471"),
        ]);
        for (off, on) in off.iter().zip(&on) {
            assert_eq!((&off.name, &off.path, &off.version, &off.found), (&on.name, &on.path, &on.version, &on.found));
        }
        fs::remove_file(&release.file).unwrap();
        let none = "agent mode is off; no menu runtime was found";
        assert_eq!(said(&release.rows(&Settings::default())), [(true, none); 4]);
        assert_eq!(said(&release.rows(&mode_on())), [(false, "no menu runtime was found"); 4]);
    }

    #[test]
    fn a_runtime_that_is_refused_leaves_the_other_rows_without_one() {
        let release = Release::new("selftest-menu-refused");
        let host = host();
        host.set_writable(&release.file);
        assert_eq!(said(&release.rows_on(host, &mode_on())), [
            (false, "the menu runtime beside the engine can be changed without administrator rights"),
            (false, "no menu runtime was found"),
            (false, "no menu runtime was found"),
            (false, "no menu runtime was found"),
        ]);
    }

    #[test]
    fn a_changed_file_fails_the_runtime_row() {
        let release = Release::new("selftest-menu-changed");
        release.scratch.write("release/menu-runtime/java/player.jar", "other");
        let rows = release.rows(&mode_on());
        assert_eq!((rows[0].ok, rows[0].detail.as_str()), (false, "the runtime's files changed"));
        assert_eq!((rows[0].path.clone(), rows[0].found.as_deref()), (shown(&release.file), Some("resources")));
        assert!(rows[1..].iter().all(|row| row.ok), "{rows:?}");
    }

    #[test]
    fn a_missing_entry_fails_the_access_row_and_is_not_added() {
        let release = Release::new("selftest-menu-no-entry");
        *release.access.there.lock().unwrap() = false;
        let rows = release.rows(&mode_on());
        assert_eq!((rows[2].ok, rows[2].detail.as_str()), (false, MISSING));
        assert_eq!(release.access.calls(), (1, 0));
    }

    /// The system's refusal keeps its number; off Windows there is no entry to look at.
    #[test]
    fn the_access_row_says_when_it_cannot_look() {
        let release = Release::new("selftest-menu-look");
        let faults = [
            (io::Error::from(io::ErrorKind::Unsupported), true, "not checked on this system"),
            (io::Error::from_raw_os_error(5), false, "cannot be read (Windows error 5)"),
            (io::Error::other("no number"), false, "cannot be read (Windows error 0)"),
        ];
        for (fault, ok, detail) in faults {
            *release.access.look_fault.lock().unwrap() = Some(fault);
            let rows = release.rows(&mode_on());
            assert_eq!((rows[2].ok, rows[2].detail.as_str()), (ok, detail));
        }
        assert_eq!(release.access.calls(), (3, 0));
    }

    #[test]
    fn a_missing_launcher_or_java_fails_its_own_row() {
        let release = Release::new("selftest-menu-no-programs");
        fs::remove_file(&release.launcher).unwrap();
        fs::remove_dir_all(&release.java_home).unwrap();
        assert_eq!(said(&release.rows(&mode_on())), [
            (true, "found, files unchanged"),
            (false, "lazymkv-menu-launch is not beside the engine"),
            (true, "the entry is there"),
            (false, "no Java 8 was found: no Java was found"),
        ]);
    }

    /// A runtime that a setting names is the owner's own, and one of the first form names its own launcher and Java:
    /// neither has the entry looked for.
    #[test]
    fn a_named_runtime_and_one_of_the_first_form_need_less() {
        let release = Release::new("selftest-menu-v1");
        let scratch = &release.scratch;
        scratch.write("root/launch", "launcher");
        scratch.write("root/drive", "driver");
        let value = json!({
            "form": RUNTIME_FORM, "root": scratch.0.join("root"), "launcher": "launch", "result": "last-line",
            "launcher_options": [], "driver": "drive",
            "files": {"launch": sha256_hex(b"launcher"), "drive": sha256_hex(b"driver")},
        });
        let own = scratch.write_path("own/runtime.json", value.to_string());
        let not_set = "not set by lazymkv for a runtime named in settings";
        let rows = release.rows(&naming(mode_on(), &own));
        assert_eq!(said(&rows), [(true, "found, files unchanged"), (true, FIRST_FORM), (true, not_set),
                                 (true, FIRST_FORM)]);
        assert_eq!((rows[0].path.clone(), rows[0].found.as_deref()), (shown(&own), Some("settings")));
        let rows = release.rows(&naming(mode_on(), &release.file));
        assert_eq!((rows[2].ok, rows[2].detail.as_str()), (true, not_set), "a named file of the second form");
        fs::write(&release.file, value.to_string()).unwrap();
        assert_eq!(said(&release.rows(&mode_on())), [(true, "found, files unchanged"), (true, FIRST_FORM),
                                                     (true, FIRST_FORM), (true, FIRST_FORM)]);
        assert_eq!(release.access.calls(), (0, 0));
    }

    /// The row at `index` fails with `detail` when the mode is on, passes with it when the mode is off, and keeps what
    /// it found either way. The other rows pass.
    fn refused_row(release: &Release, index: usize, detail: &str) -> SelfTestCheck {
        let on = release.rows(&mode_on());
        assert_eq!((on[index].ok, on[index].detail.as_str()), (false, detail));
        assert!(on.iter().enumerate().all(|(at, row)| row.ok == (at != index)), "{on:?}");
        let off = release.rows(&Settings::default());
        let said = format!("agent mode is off; {detail}");
        assert_eq!(off[index], SelfTestCheck { ok: true, code: CheckCode::ModeOff, detail: said, ..on[index].clone() });
        on[index].clone()
    }

    const NOT_ASCII: &str = "cannot be used: its path has a letter outside ASCII";

    #[test]
    fn a_runtime_folder_the_gate_refuses_fails_the_runtime_row() {
        let mut release = Release::new("selftest-menu-runtime-letters");
        let file = hashed_release(&release.scratch, "rel\u{e9}ase");
        release.seam.release_runtime = Some(file.clone());
        let row = refused_row(&release, 0, &format!("the menu runtime's folder {NOT_ASCII}"));
        assert_eq!((row.path, row.found.as_deref()), (shown(&file), Some("resources")));
        // The files are looked at first.
        release.scratch.write("rel\u{e9}ase/menu-runtime/java/player.jar", "other");
        assert_eq!(release.rows(&mode_on())[0].detail, "the runtime's files changed");
    }

    #[test]
    fn a_work_folder_the_gate_refuses_fails_the_launcher_row() {
        let mut release = Release::new("selftest-menu-work-letters");
        release.seam.menu_work = Some(PathBuf::from("/made-up/w\u{f6}rk"));
        let row = refused_row(&release, 1, &format!("the menu work folder {NOT_ASCII}"));
        assert_eq!(row.path, shown(&release.launcher));
        release.seam.menu_work = None;
        let unknown = "the user's own folder is not known (LOCALAPPDATA is not set where the engine runs)";
        assert_eq!(refused_row(&release, 1, unknown).path, shown(&release.launcher));
        // The launcher is looked at first.
        fs::remove_file(&release.launcher).unwrap();
        assert_eq!(release.rows(&mode_on())[1].detail, "lazymkv-menu-launch is not beside the engine");
    }

    /// AP-R7. A runtime file of the first form changes nothing about it.
    #[test]
    fn the_launchers_row_says_that_agent_mode_waits() {
        let mut release = Release::new("selftest-menu-protected");
        release.seam.refused = Some(PROTECTED);
        let waits = "agent mode does not work yet while Windows' Administrator protection is on";
        refused_row(&release, 1, waits);
        let first_form = naming(mode_on(), &v1_file(&release.scratch, "runtime.json"));
        let row = &release.rows(&first_form)[1];
        assert_eq!((row.ok, row.detail.as_str()), (false, waits));
    }

    #[test]
    fn a_java_home_the_gate_refuses_fails_the_java_row() {
        let mut release = Release::new("selftest-menu-java-letters");
        let home = java(&release.scratch, "jav\u{e1}", "1.8.0_471", X64);
        release.seam.registry = registry_of(&home);
        let row = refused_row(&release, 3, &format!("Java's folder {NOT_ASCII}"));
        assert_eq!((row.path, row.version.as_deref()), (shown(&real_path(&home).unwrap()), Some("1.8.0_471")));
    }

    /// A host that must not be asked who can write a file: the release is asked that before any file of it is read.
    struct NoLook;

    impl Host for NoLook {
        fn now_unix(&self) -> u64 { 0 }
        fn now_ms(&self) -> u64 { 0 }
        fn local_date(&self) -> String { String::new() }
        fn local_time(&self, _: u64) -> String { String::new() }
        fn makemkv_app_key(&self) -> Option<String> { None }
        fn makemkv_debug_log(&self) -> Option<PathBuf> { None }
        fn running_processes(&self) -> Vec<String> { Vec::new() }
        fn volume_label(&self, _: &Path) -> Option<String> { None }
        fn default_install_path(&self, _: Tool) -> Option<PathBuf> { None }
        fn user_writable(&self, path: &Path) -> bool { panic!("the release is looked at: {path:?}") }
    }

    #[test]
    fn a_cancelled_self_test_does_not_work_the_four_rows_out() {
        let release = Release::new("selftest-menu-cancelled");
        let cancel = CancelToken::default();
        cancel.cancel();
        let env = CheckEnv { cancel, ..release.env(Arc::new(NoLook)) };
        let detail = "the self-test was cancelled before this check ran";
        for settings in [mode_on(), Settings::default()] {
            let names = ["menu_runtime", "menu_launcher", "menu_access", "menu_java"];
            let stopped = names.map(|name| check(name, CheckCode::Cancelled, detail.to_string()));
            assert_eq!(menu_rows(&env, &settings), stopped);
        }
        assert_eq!(release.access.calls(), (0, 0));
    }

    #[test]
    fn no_row_starts_a_program() {
        let release = Release::new("selftest-menu-starts");
        for settings in [mode_on(), Settings::default()] {
            let names: Vec<String> = release.rows(&settings).into_iter().map(|row| row.name).collect();
            assert_eq!(names, ["menu_runtime", "menu_launcher", "menu_access", "menu_java"]);
        }
        // The seam's own starter panics when it is called.
        assert_eq!(release.starts.0.load(Ordering::SeqCst), 0);
    }

    /// As with a runtime on a share, which reads but has no path on a drive: no folder is there to check or to look at.
    #[test]
    fn a_runtime_without_a_real_path_gives_its_reason_for_the_files_and_the_entry() {
        let scratch = Scratch::new("selftest-menu-unreal");
        let access = Arc::new(Access::default());
        let seam = AgentSeam { release_runtime: Some(release(&scratch, "release")), ..bare_seam(&access) };
        let host = FakeHost::new("2026-12-27", 1_800_000_000);
        let found = found_runtime(&seam, &host, &Settings::default()).unwrap();
        let reason = "the menu runtime's folder cannot be used: its path cannot be read";
        let found = FoundRuntime { real: Err(reason.to_string()), ..found };
        for row in [runtime_check(&found), access_check(&seam, &found)] {
            assert_eq!((row.ok, row.detail.as_str()), (false, reason), "{}", row.name);
        }
        assert_eq!(access.calls(), (0, 0));
    }
}
