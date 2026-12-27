//! A made-up menu runtime under a scratch folder (agent mode step 4, pull request 2, Task 4): `ROOT/bin` holds a copy
//! of the stand-in `fake-menu-runtime` under the launcher's name and an empty file as the driver, `ROOT/disc/d01`
//! holds a made-up `fake-menu.json`, and a runtime file beside the root names both with their true SHA-256. The tests
//! of the session, of the agent's command and of the replayer start sessions on it. Nothing here names a real disc.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use lazymkv_core::testsupport::Scratch;
use lazymkv_tools::menu_run::command::STATE_FILE;
use lazymkv_tools::menu_run::runtime::{read_runtime, sha256_hex, Runtime, RUNTIME_FORM};
use lazymkv_tools::menu_run::Profile;
use serde_json::json;

/// The launcher's relative name in a made-up runtime (with the system's program suffix).
pub fn launcher_name() -> String {
    format!("bin/sbrun{}", std::env::consts::EXE_SUFFIX)
}

/// The driver's relative name in a made-up runtime.
pub const DRIVER_NAME: &str = "bin/menu_drive";

/// A script that goes down and enters, waits for playlist 800, takes the picture `a1` and writes a state line.
pub const MENU_SCRIPT: &[u8] = b"key DOWN\nkey ENTER\nuntil PLAYLIST 800 30000\nshot a1\nstate\n";

/// The made-up menu of a disc: nothing pressed is playlist 1; `ENTER` is playlist 800 with audio 1 and no
/// subtitle; `DOWN ENTER` is playlist 800 with audio 2 and subtitle 3 shown. `result` is `last-line` or `exit-code`.
pub fn menu_json(result: &str, fault: Option<&str>) -> String {
    json!({
        "result": result,
        "effects": {
            "": {"playlist": 1, "audio": 1, "pg": 4095, "pg_on": 0},
            "ENTER": {"playlist": 800, "audio": 1, "pg": 4095, "pg_on": 0},
            "DOWN ENTER": {"playlist": 800, "audio": 2, "pg": 3, "pg_on": 1},
        },
        "clock": 4.25,
        "frame": [16, 12],
        "fault": fault,
    })
    .to_string()
}

/// A made-up player profile.
pub fn profile() -> Profile {
    Profile {
        region: "A".to_string(),
        country: "us".to_string(),
        menu_lang: "eng".to_string(),
        audio_lang: "fra".to_string(),
        pg_lang: "deu".to_string(),
    }
}

/// A made-up runtime: the scratch folder that holds it (removed when dropped), the runtime as read from its file,
/// the file's path and the result form of its discs.
pub struct MenuRoot {
    pub scratch: Scratch,
    pub rt: Runtime,
    pub runtime_file: PathBuf,
    pub result: String,
}

/// A made-up runtime whose disc `d01` has no fault; `result` is `last-line` or `exit-code`.
pub fn runtime(tag: &str, result: &str) -> MenuRoot {
    runtime_with(tag, result, None)
}

/// A made-up runtime whose disc `d01` has `fault`. The launcher gets the option `--mitigations` in either form.
pub fn runtime_with(tag: &str, result: &str, fault: Option<&str>) -> MenuRoot {
    let scratch = Scratch::new(tag);
    let root = scratch.0.join("root");
    fs::create_dir_all(root.join("bin")).unwrap();
    // A copy, not a hard link: the hash check reads through `read_plain`, which refuses a file with two links.
    let launcher = root.join(launcher_name());
    fs::copy(env!("CARGO_BIN_EXE_fake-menu-runtime"), &launcher).unwrap();
    fs::write(root.join(DRIVER_NAME), b"").unwrap();
    let runtime_file = scratch.0.join("runtime.json");
    let value = json!({
        "form": RUNTIME_FORM,
        "root": root.to_str().unwrap(),
        "launcher": launcher_name(),
        "result": result,
        "launcher_options": ["--mitigations"],
        "driver": DRIVER_NAME,
        "files": { launcher_name(): stand_in_hash(), DRIVER_NAME: sha256_hex(b"") },
    });
    fs::write(&runtime_file, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    let rt = read_runtime(&runtime_file, None).unwrap();
    let made = MenuRoot { scratch, rt, runtime_file, result: result.to_string() };
    made.add_disc("d01", fault);
    made
}

impl MenuRoot {
    /// The runtime's root, as the runtime file spells it.
    pub fn root(&self) -> &Path {
        &self.rt.work
    }

    /// Adds the disc `ROOT/disc/NAME` with the made-up menu, in the runtime's result form, and `fault`.
    pub fn add_disc(&self, name: &str, fault: Option<&str>) {
        let disc = self.root().join("disc").join(name);
        fs::create_dir_all(&disc).unwrap();
        fs::write(disc.join("fake-menu.json"), menu_json(&self.result, fault)).unwrap();
    }

    /// The folder of the session `job/folder/session` under the root.
    pub fn session_dir(&self, session: &str) -> PathBuf {
        session.split('/').fold(self.root().join("run"), |path, part| path.join(part))
    }

    /// The path of a role's state file (T5-2): `STATE_FILE` in the scratch folder's `cmd-ROLE/`, which is made, a
    /// folder of its own beside a work folder `scratch/work`.
    pub fn state_file(&self, role: &str) -> PathBuf {
        let folder = self.scratch.0.join(format!("cmd-{role}"));
        fs::create_dir_all(&folder).unwrap();
        folder.join(STATE_FILE)
    }
}

/// The SHA-256 of the stand-in program, worked out once.
fn stand_in_hash() -> String {
    static HASH: OnceLock<String> = OnceLock::new();
    HASH.get_or_init(|| sha256_hex(&fs::read(env!("CARGO_BIN_EXE_fake-menu-runtime")).unwrap())).clone()
}
