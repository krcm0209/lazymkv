//! Puts the program's icon and its version into it and sets the size of its stack.

use std::path::PathBuf;

/// The manifest of the root workspace, whose version the release has; the app's own workspace has none of its own.
const ROOT_MANIFEST: &str = "../../Cargo.toml";

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=assets/icons/app.rc");
    println!("cargo::rerun-if-changed=assets/icons/app.ico");
    println!("cargo::rerun-if-changed={ROOT_MANIFEST}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // The size GPUI Kit links its own programs with (its .cargo/config.toml).
    println!("cargo::rustc-link-arg-bins=/STACK:8000000");
    let manifest = std::fs::read_to_string(ROOT_MANIFEST).expect("the root's Cargo.toml is read");
    let version = workspace_version(&manifest).expect("the root's [workspace.package] has a version");
    let made = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo names the folder for what is made"));
    std::fs::write(made.join("version.h"), version_header(version)).expect("version.h is written");
    // No manifest here: GPUI embeds one, and a program can hold only one.
    let folders = [PathBuf::from("assets/icons"), made];
    embed_resource::compile("assets/icons/app.rc", embed_resource::ParamsIncludeDirs(folders))
        .manifest_required()
        .expect("the icon and the version are compiled into a resource");
}

/// The `version` of the manifest's `[workspace.package]`.
fn workspace_version(manifest: &str) -> Option<&str> {
    let mut lines = manifest.lines().map(str::trim).skip_while(|line| *line != "[workspace.package]").skip(1);
    let line = lines.by_ref().take_while(|line| !line.starts_with('[')).find(|line| line.starts_with("version ="))?;
    line.split('"').nth(1)
}

/// What app.rc takes from here: the version as text, and as the four numbers that Windows compares, of which the last
/// is 0. Of a part that is not only digits, such as `0-rc1`, the digits it begins with count.
fn version_header(version: &str) -> String {
    let mut numbers = version.split('.').map(|part| {
        let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
        digits.parse::<u16>().unwrap_or(0)
    });
    let mut next = || numbers.next().unwrap_or(0);
    let (major, minor, patch) = (next(), next(), next());
    format!("#define LAZYMKV_VERSION \"{version}\"\n#define LAZYMKV_VERSION_NUMBERS {major},{minor},{patch},0\n")
}
