//! The version resource that build.rs writes into the program, read back from the built file.
#![cfg(windows)]

use std::process::Command;

#[test]
fn the_program_says_its_name_and_the_version_of_the_roots_manifest() {
    let manifest = include_str!("../../../Cargo.toml");
    let package = manifest.split("[workspace.package]").nth(1).expect("the root has a [workspace.package]");
    let line = package.lines().find(|line| line.starts_with("version = ")).expect("it has a version");
    let version = line.split('"').nth(1).expect("the version is in quotes");

    // .NET reads the resource, so the test needs no call of Windows of its own.
    let ask = "$said = [System.Diagnostics.FileVersionInfo]::GetVersionInfo($env:LAZYMKV_PROGRAM); \
               @($said.ProductName, $said.ProductVersion, $said.FileVersion, $said.OriginalFilename, \
               $said.FileDescription) -join '|'";
    let output = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", ask])
        .env("LAZYMKV_PROGRAM", env!("CARGO_BIN_EXE_lazymkv"))
        .output()
        .expect("powershell starts");
    assert!(output.status.success(), "{}", output.status);
    let said = String::from_utf8_lossy(&output.stdout);
    assert_eq!(said.trim(), format!("lazymkv|{version}|{version}|lazymkv.exe|lazymkv"));
}
