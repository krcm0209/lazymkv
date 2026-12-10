//! A made-up menu runtime under a scratch folder (agent mode step 4, pull request 2, Task 4): `ROOT/bin` holds a copy
//! of the stand-in `fake-menu-runtime` under the launcher's name and an empty file as the driver, `ROOT/disc/d01`
//! holds a made-up `fake-menu.json`, and a runtime file beside the root names both with their true SHA-256. The tests
//! of the session, of the agent's command and of the replayer start sessions on it. Nothing here names a real disc.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use lazymkv_core::testsupport::Scratch;
use lazymkv_tools::menu_run::runtime::{read_runtime, Runtime, RUNTIME_FORM};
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

/// The made-up menu of a disc: nothing pressed is playlist 1; `DOWN ENTER` is playlist 800 with audio 2 and
/// subtitle 3 shown. `result` is `last-line` or `exit-code`.
pub fn menu_json(result: &str, fault: Option<&str>) -> String {
    json!({
        "result": result,
        "effects": {
            "": {"playlist": 1, "audio": 1, "pg": 4095, "pg_on": 0},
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
    let rt = read_runtime(&runtime_file).unwrap();
    let made = MenuRoot { scratch, rt, runtime_file, result: result.to_string() };
    made.add_disc("d01", fault);
    made
}

impl MenuRoot {
    /// The runtime's root, as the runtime file spells it.
    pub fn root(&self) -> &Path {
        &self.rt.root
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
}

/// The SHA-256 of the stand-in program, worked out once.
fn stand_in_hash() -> String {
    static HASH: OnceLock<String> = OnceLock::new();
    HASH.get_or_init(|| sha256_hex(&fs::read(env!("CARGO_BIN_EXE_fake-menu-runtime")).unwrap())).clone()
}

/// The SHA-256 of `bytes` in lower-case hex. This crate has no hash library, so the tests carry the short standard
/// algorithm (FIPS 180-4) themselves.
pub fn sha256_hex(bytes: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98,
        0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
        0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8,
        0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
        0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
        0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
        0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut state: [u32; 8] =
        [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut message = bytes.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&((bytes.len() as u64) * 8).to_be_bytes());
    for block in message.chunks(64) {
        let mut w = [0u32; 64];
        for (index, word) in block.chunks(4).enumerate() {
            w[index] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choice = (e & f) ^ (!e & g);
            let t1 = h.wrapping_add(s1).wrapping_add(choice).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(majority);
            (h, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(t1), c, b, a, t1.wrapping_add(t2));
        }
        for (word, add) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *word = word.wrapping_add(add);
        }
    }
    state.iter().map(|word| format!("{word:08x}")).collect()
}
