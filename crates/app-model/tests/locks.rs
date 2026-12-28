//! The desktop app has a workspace and a lock file of its own (its design, part 4). This compares the two lock files.

use std::path::Path;

/// One `[[package]]` of a lock file.
#[derive(Default)]
struct Package {
    name: String,
    version: String,
    /// As the file has them: `name`, or `name 1.2.3` when the file holds several versions of that crate.
    dependencies: Vec<String>,
}

struct Lock(Vec<Package>);

/// Reads the lock file at `path`, seen from this crate's folder. Cargo writes one entry per line.
fn lock(path: &str) -> Lock {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(path))
        .unwrap_or_else(|error| panic!("{path} cannot be read: {error}"));
    let quoted = |line: &str, before: &str| Some(line.strip_prefix(before)?.split('"').next()?.to_string());
    let mut packages: Vec<Package> = Vec::new();
    for line in text.lines() {
        if line == "[[package]]" {
            packages.push(Package::default());
        }
        let Some(package) = packages.last_mut() else { continue };
        if let Some(name) = quoted(line, "name = \"") {
            package.name = name;
        } else if let Some(version) = quoted(line, "version = \"") {
            package.version = version;
        } else if let Some(dependency) = quoted(line, " \"") {
            package.dependencies.push(dependency);
        }
    }
    Lock(packages)
}

impl Lock {
    /// The name and version of each crate that the crate `own` uses; none when the file does not hold `own`.
    fn dependencies_of(&self, own: &str) -> Vec<(String, String)> {
        let own = self.0.iter().filter(|package| package.name == own);
        let lines = own.flat_map(|package| &package.dependencies);
        lines.map(|line| self.resolved(line)).map(|(name, version)| (name.into(), version.into())).collect()
    }

    /// The version of the crate `name` that the crate `own` uses.
    fn version_for(&self, own: &str, name: &str) -> Option<&str> {
        let own = self.0.iter().find(|package| package.name == own)?;
        own.dependencies.iter().map(|line| self.resolved(line)).find(|(found, _)| *found == name).map(|found| found.1)
    }

    /// The name and version a dependency's line stands for. Without a version it is the only one the file holds.
    fn resolved<'a>(&'a self, line: &'a str) -> (&'a str, &'a str) {
        if let Some((name, version)) = line.split_once(' ') {
            return (name, version);
        }
        let package = self.0.iter().find(|package| package.name == line);
        (line, &package.unwrap_or_else(|| panic!("the lock file names {line} and does not hold it")).version)
    }
}

/// Our own crates get the same version of each crate they name in both lock files (design part 4). They name nine
/// today, not counting each other.
#[test]
fn our_crates_use_the_same_versions_in_both_locks() {
    let (root, app) = (lock("../../Cargo.lock"), lock("../ui/Cargo.lock"));
    let mut compared = 0;
    for own in ["lazymkv-core", "lazymkv-platform", "lazymkv-app-model"] {
        for (name, version) in root.dependencies_of(own) {
            if name.starts_with("lazymkv-") {
                continue;
            }
            let in_app = app.version_for(own, &name);
            // The app's lock can hold several versions of a crate; cargo then wants to know which one is to move.
            let moves = in_app.map_or(name.clone(), |old| format!("{name}@{old}"));
            assert_eq!(in_app, Some(version.as_str()), "{own} uses {name}; run: \
                cargo update --manifest-path crates/ui/Cargo.toml -p {moves} --precise {version}");
            compared += 1;
        }
    }
    assert!(compared >= 9, "only {compared} compared, so the reading of the lock files is broken");
}
