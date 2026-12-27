//! The self-test's four rows about agent mode's menu runtime (MR3-R21): `menu_runtime`, `menu_launcher`,
//! `menu_access` and `menu_java`. They say what a job's gate would find. They only read: no program is started, no
//! access entry is added and nothing is changed.

use lazymkv_core::ipc::SelfTestCheck;
use lazymkv_core::settings::Settings;
use lazymkv_platform::Host;
use lazymkv_tools::menu_java::find_menu_java;
use lazymkv_tools::menu_run::runtime::{check_files_in, Layout};
use lazymkv_tools::Found;
use std::io;

use crate::menu_map::{beside, AgentSeam};
use crate::menu_runtime::{folder_of, found_runtime, FoundRuntime, LAUNCHER_NAME, NO_RUNTIME};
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
const ENTRY_MISSING: &str = "missing; the next job with the mode on sets it, and so does a restart of the engine";
/// Off Windows there is no access entry.
const ENTRY_NOT_CHECKED: &str = "not checked on this system";

/// The four rows for `settings`. With the mode off each passes, and its detail says so before what was found.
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
            check(name, false, detail.to_string())
        }),
    };
    if !settings.menu_agent_command.is_off() {
        return checks;
    }
    checks.map(|row| SelfTestCheck { ok: true, detail: format!("{MODE_OFF}{}", row.detail), ..row })
}

/// The runtime file that was found, and whether its files have their hashes.
fn runtime_check(found: &FoundRuntime) -> SelfTestCheck {
    // The folder the runner takes the files from: a file of the first form names it.
    let programs = match found.parsed.layout {
        Layout::V1 => Ok(found.parsed.programs.as_path()),
        Layout::V2 => found.real.as_ref().map(|file| folder_of(file)).map_err(String::as_str),
    };
    let unchanged =
        programs.and_then(|folder| check_files_in(folder, &found.parsed.files).map_err(|_| FILES_CHANGED));
    let (ok, detail) = match unchanged {
        Ok(()) => (true, FILES_UNCHANGED),
        Err(reason) => (false, reason),
    };
    let source = if found.named { Found::Settings } else { Found::Resources };
    SelfTestCheck {
        path: Some(found.file.display().to_string()),
        found: found_text(source),
        ..check(RUNTIME, ok, detail.to_string())
    }
}

/// The launcher beside the engine, held to the gate's rule.
fn launcher_check(seam: &AgentSeam, host: &dyn Host, found: &FoundRuntime) -> SelfTestCheck {
    if found.parsed.layout == Layout::V1 {
        return check(LAUNCHER, true, FIRST_FORM.to_string());
    }
    match beside(host, LAUNCHER_NAME, seam.launcher.as_deref()) {
        Ok(path) => SelfTestCheck {
            path: Some(path.display().to_string()),
            ..check(LAUNCHER, true, LAUNCHER_BESIDE.to_string())
        },
        Err(reason) => check(LAUNCHER, false, reason),
    }
}

/// The access entry on the folder of the release's runtime, looked at and never added.
fn access_check(seam: &AgentSeam, found: &FoundRuntime) -> SelfTestCheck {
    let row = |ok, detail: &str| check(ACCESS, ok, detail.to_string());
    if found.named {
        return row(true, NAMED_NOT_SET);
    }
    if found.parsed.layout == Layout::V1 {
        return row(true, FIRST_FORM);
    }
    let file = match &found.real {
        Ok(file) => file,
        Err(reason) => return row(false, reason),
    };
    match seam.access.present(folder_of(file)) {
        Ok(true) => row(true, ENTRY_THERE),
        Ok(false) => row(false, ENTRY_MISSING),
        Err(error) if error.kind() == io::ErrorKind::Unsupported => row(true, ENTRY_NOT_CHECKED),
        Err(error) => row(false, &format!("cannot be read (Windows error {})", error.raw_os_error().unwrap_or(0))),
    }
}

/// The Java 8 that would play the menus, with its home and version.
fn java_check(seam: &AgentSeam, host: &dyn Host, settings: &Settings, found: &FoundRuntime) -> SelfTestCheck {
    if found.parsed.layout == Layout::V1 {
        return check(JAVA, true, FIRST_FORM.to_string());
    }
    match find_menu_java(settings, host, seam.path_var.as_deref(), &*seam.registry) {
        Ok(java) => SelfTestCheck {
            path: Some(java.home.display().to_string()),
            version: Some(java.version.clone()),
            ..check(JAVA, true, format!("Java {}", java.version))
        },
        Err(none) => check(JAVA, false, none.sentence()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use lazymkv_core::testsupport::Scratch;
    use lazymkv_platform::fakes::FakeHost;

    use crate::menu_runtime::testparts::{bare_seam, release, Access};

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
