//! Finds the Java 8 that plays a disc's menu in agent mode (MR3-R7). The engine runs with raised rights, so nothing is
//! started: a Java is judged by its files alone. The ripping program's Java check is another one (`find_tool`).

use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use lazymkv_core::job::Tool;
use lazymkv_core::settings::Settings;
use lazymkv_platform::{read_plain, Host};

use crate::lookup::{exe_name, find_tool, Found};
use crate::menu_run::places::real_path;

/// The registry key, below `HKEY_LOCAL_MACHINE`, of an installed Java 8 runtime.
pub const JRE_KEY: &str = r"SOFTWARE\JavaSoft\Java Runtime Environment\1.8";
/// The registry key, below `HKEY_LOCAL_MACHINE`, of an installed Java 8 development kit.
pub const JDK_KEY: &str = r"SOFTWARE\JavaSoft\Java Development Kit\1.8";
/// The value of either key that names the installation's folder.
pub const HOME_VALUE: &str = "JavaHome";

/// The most bytes a `release` file may have.
const RELEASE_MAX: u64 = 64 * 1024;
/// The longest version that is repeated in a sentence, a plan file or a map.
const VERSION_MAX: usize = 32;
/// The machine word of a program file built for 64-bit x86.
const MACHINE_X64: u16 = 0x8664;

/// A Java 8 that can play a menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuJava {
    /// Its home folder, the one that holds `bin\server\jvm.dll`, as a real path.
    pub home: PathBuf,
    /// Its version, such as `1.8.0_471`; `1.8` for an installation of the registry that says no more.
    pub version: String,
    /// Which source gave it.
    pub found: Found,
}

/// Why no Java can play a menu.
#[derive(Debug, PartialEq, Eq)]
pub enum NoJava {
    /// There is no Java to judge.
    None,
    /// A Java of another version, which is named.
    Other(String),
    /// A Java 8 that is not 64-bit.
    NotSixtyFour,
    /// A Java that does not say which version it is.
    NoVersion,
}

impl NoJava {
    /// The reason in plain words.
    pub fn sentence(&self) -> String {
        let reason = match self {
            NoJava::None => "no Java was found".to_string(),
            NoJava::Other(version) => format!("found Java {version}"),
            NoJava::NotSixtyFour => "the Java 8 found is not 64-bit".to_string(),
            NoJava::NoVersion => "the Java found does not say its version".to_string(),
        };
        format!("no Java 8 was found: {reason}")
    }
}

/// A Java home, as it was found.
struct Home {
    /// The folder that holds the virtual machine.
    path: PathBuf,
    /// The kit's top folder, when the home is a kit's `jre` folder. Told from the folder's spelling, since the `jre`
    /// of a kit may be a link to elsewhere.
    kit: Option<PathBuf>,
}

/// Finds the Java 8 that plays the menus (MR3-R7). A Java named in `tool_paths.java` is the only candidate. Otherwise
/// the candidates are the registry's runtime, the registry's kit and every `PATH` folder named `bin` that holds the
/// Java program, where the user can write nothing that decides which Java runs. Of those that pass, the one with the
/// highest update number is taken, the earlier one of two equal ones. When none passes, the first candidate's reason
/// comes back.
pub fn find_menu_java(
    settings: &Settings,
    host: &dyn Host,
    path_var: Option<&OsStr>,
    registry: &dyn Fn(&str, &str) -> Option<String>,
) -> Result<MenuJava, NoJava> {
    if settings.tool_paths.java.as_deref().is_some_and(|named| !named.trim().is_empty()) {
        // A named program is all `find_tool` looks at, so it reaches no other source.
        let program = find_tool(Tool::Java, settings, None, host, None).map(|location| location.path);
        return named_java(program.filter(|program| program.is_file()).ok_or(NoJava::None)?);
    }
    let registered = [JRE_KEY, JDK_KEY]
        .into_iter()
        .filter_map(|key| registry(key, HOME_VALUE))
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .filter_map(|folder| home_in(&folder).and_then(real_home))
        .map(|home| (home, Found::InstallFolder));
    let on_path = path_var
        .into_iter()
        .flat_map(std::env::split_paths)
        .filter(|folder| folder.is_absolute())
        // The folder behind any link is judged, since that is what is handed on.
        .filter_map(|folder| real_path(&folder).ok())
        .filter(|folder| {
            let program = folder.join(exe_name(Tool::Java));
            program.is_file() && !host.user_writable(folder) && !host.user_writable(&program)
        })
        .filter_map(|folder| home_of_bin(&folder).and_then(real_home))
        .filter(|home| !home_writable(host, home))
        .map(|home| (home, Found::Path));

    let mut best: Option<MenuJava> = None;
    let mut first_refusal = None;
    for (home, found) in registered.chain(on_path) {
        match judge(home, found) {
            Ok(java) if best.as_ref().is_none_or(|best| update(&java.version) > update(&best.version)) => {
                best = Some(java);
            }
            Ok(_) => {}
            Err(refusal) => {
                first_refusal.get_or_insert(refusal);
            }
        }
    }
    best.ok_or_else(|| first_refusal.unwrap_or(NoJava::None))
}

/// The Java whose program `tool_paths.java` names.
fn named_java(program: PathBuf) -> Result<MenuJava, NoJava> {
    // A program that stands in no Java home has no version to say.
    let mut home = program.parent().and_then(home_of_bin).ok_or(NoJava::NoVersion)?;
    // A named Java whose home cannot be made a real path goes on as spelled: the engine's next check makes it real
    // again and has the words for what is wrong with it.
    if let Ok(real) = real_path(&home.path) {
        home.path = real;
    }
    judge(home, Found::Settings)
}

/// The home of the Java whose programs are in `folder`, when `folder` is named `bin`.
fn home_of_bin(folder: &Path) -> Option<Home> {
    folder.parent().filter(|_| is_named(folder, "bin")).and_then(home_in)
}

/// The Java home at `folder`: `folder` itself when it holds the virtual machine, else its `jre` folder when that one
/// does, as in a development kit.
fn home_in(folder: &Path) -> Option<Home> {
    if jvm(folder).is_file() {
        let kit = folder.parent().filter(|_| is_named(folder, "jre")).map(Path::to_path_buf);
        return Some(Home { path: folder.to_path_buf(), kit });
    }
    let jre = folder.join("jre");
    jvm(&jre).is_file().then(|| Home { path: jre, kit: Some(folder.to_path_buf()) })
}

/// `home` with its folder made a real path; `None` when it cannot be.
fn real_home(home: Home) -> Option<Home> {
    Some(Home { path: real_path(&home.path).ok()?, ..home })
}

fn is_named(folder: &Path, name: &str) -> bool {
    folder.file_name().is_some_and(|own| own.eq_ignore_ascii_case(name))
}

/// Whether the user can write a file or folder that decides which Java `home` is: the home, its `bin` (the driver's
/// library path), the folder of its virtual machine and that file, and the `release` file that says its version with
/// the folder it is in.
fn home_writable(host: &dyn Host, home: &Home) -> bool {
    let jvm = jvm(&home.path);
    let bin = home.path.join("bin");
    let server = bin.join("server");
    if [&home.path, &bin, &server, &jvm].into_iter().any(|path| host.user_writable(path)) {
        return true;
    }
    stated_version(home)
        .is_some_and(|(folder, _)| host.user_writable(folder) || host.user_writable(&folder.join("release")))
}

fn jvm(home: &Path) -> PathBuf {
    home.join("bin").join("server").join("jvm.dll")
}

/// Judges the Java home `home`: its version first, then whether it is 64-bit.
fn judge(home: Home, found: Found) -> Result<MenuJava, NoJava> {
    let version = match stated_version(&home).map(|(_, version)| version) {
        Some(version) if !version.starts_with("1.8.") => return Err(NoJava::Other(printable(&version))),
        Some(version) if version.len() > "1.8.".len() && version == printable(&version) => version,
        // The registry's key says `1.8` of its own installation.
        None if found == Found::InstallFolder => "1.8".to_string(),
        _ => return Err(NoJava::NoVersion),
    };
    // A virtual machine whose header cannot be read is reported as not 64-bit.
    if !is_64_bit(&jvm(&home.path)).unwrap_or(false) {
        return Err(NoJava::NotSixtyFour);
    }
    Ok(MenuJava { home: home.path, version, found })
}

/// What a `release` file says the version of `home` is, and the folder of that file: the home's own, else the one in
/// the kit's top folder.
fn stated_version(home: &Home) -> Option<(&Path, String)> {
    std::iter::once(home.path.as_path())
        .chain(home.kit.as_deref())
        .find_map(|folder| release_version(folder).map(|version| (folder, version)))
}

/// The `JAVA_VERSION` of `folder`'s `release` file, without its quotes; `None` when the file cannot be read as a plain
/// file of at most 64 KiB or says no version. `1.8` alone is no version: it names no release of Java 8.
fn release_version(folder: &Path) -> Option<String> {
    let bytes = read_plain(&folder.join("release"), RELEASE_MAX).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let value = text.lines().find_map(|line| line.strip_prefix("JAVA_VERSION="))?;
    let value = value.trim().trim_matches('"');
    (!printable(value).is_empty() && value != "1.8").then(|| value.to_string())
}

/// The printable ASCII characters of `version`, at most 32.
fn printable(version: &str) -> String {
    version.chars().filter(|c| c.is_ascii_graphic() || *c == ' ').take(VERSION_MAX).collect()
}

/// The update number of `version`: the digits after `_`, 0 when there are none.
fn update(version: &str) -> u32 {
    let after = version.split_once('_').map_or("", |(_, after)| after);
    after.split(|c: char| !c.is_ascii_digit()).next().and_then(|digits| digits.parse().ok()).unwrap_or(0)
}

/// Whether the header of the program file at `path` says 64-bit x86. Only the header is read.
fn is_64_bit(path: &Path) -> io::Result<bool> {
    let mut file = File::open(path)?;
    // The old header: `MZ` first, and at 0x3C where the new header stands.
    let mut old = [0u8; 0x40];
    file.read_exact(&mut old)?;
    let offset = u32::from_le_bytes([old[0x3c], old[0x3d], old[0x3e], old[0x3f]]);
    // The new header: its signature, then the machine word.
    let mut new = [0u8; 6];
    file.seek(SeekFrom::Start(u64::from(offset)))?;
    file.read_exact(&mut new)?;
    Ok(old.starts_with(b"MZ") && new.starts_with(b"PE\0\0") && u16::from_le_bytes([new[4], new[5]]) == MACHINE_X64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{link_dir, temp_dir};
    use lazymkv_core::settings::ToolPaths;
    use std::fs;

    const X64: u16 = 0x8664;
    const X86: u16 = 0x014c;

    /// A host that calls exactly these paths user-writable.
    struct TestHost(Vec<PathBuf>);

    impl Host for TestHost {
        fn now_unix(&self) -> u64 { 0 }
        fn now_ms(&self) -> u64 { 0 }
        fn local_date(&self) -> String { String::new() }
        fn local_time(&self, _: u64) -> String { String::new() }
        fn makemkv_app_key(&self) -> Option<String> { None }
        fn makemkv_debug_log(&self) -> Option<PathBuf> { None }
        fn running_processes(&self) -> Vec<String> { Vec::new() }
        fn volume_label(&self, _: &Path) -> Option<String> { None }
        fn default_install_path(&self, _: Tool) -> Option<PathBuf> { None }
        fn user_writable(&self, path: &Path) -> bool { self.0.iter().any(|writable| writable == path) }
    }

    /// Writes a virtual machine's header, built for `machine`, into `home`.
    fn put_jvm(home: &Path, machine: u16) {
        let mut bytes = vec![0u8; 0x86];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        bytes[0x84..].copy_from_slice(&machine.to_le_bytes());
        fs::create_dir_all(home.join("bin").join("server")).unwrap();
        fs::write(jvm(home), bytes).unwrap();
    }

    fn put_release(folder: &Path, version: &str) {
        fs::create_dir_all(folder).unwrap();
        fs::write(folder.join("release"), format!("JAVA_VERSION=\"{version}\"\nOS_ARCH=\"amd64\"\n")).unwrap();
    }

    /// Writes the Java program into `home`'s `bin` and returns it.
    fn put_program(home: &Path) -> PathBuf {
        let program = home.join("bin").join(exe_name(Tool::Java));
        fs::create_dir_all(home.join("bin")).unwrap();
        fs::write(&program, b"x").unwrap();
        program
    }

    /// A 64-bit runtime in `root/<name>` with its program; `version` of `None` leaves the `release` file out.
    fn runtime(root: &Path, name: &str, version: Option<&str>) -> PathBuf {
        let home = root.join(name);
        put_jvm(&home, X64);
        put_program(&home);
        if let Some(version) = version {
            put_release(&home, version);
        }
        home
    }

    /// A development kit in `root/<name>`: the programs in `bin`, the virtual machine under `jre`, `release` at the
    /// top.
    fn kit(root: &Path, name: &str, version: &str) -> PathBuf {
        let top = root.join(name);
        put_jvm(&top.join("jre"), X64);
        put_program(&top);
        put_release(&top, version);
        top
    }

    fn named(program: &Path) -> Settings {
        let java = Some(program.to_str().unwrap().to_string());
        Settings { tool_paths: ToolPaths { java, ..ToolPaths::default() }, ..Settings::default() }
    }

    /// `find_menu_java` with a registry of these (key, folder) pairs and a `PATH` of these folders.
    fn find_judged(
        settings: &Settings,
        host: &TestHost,
        registered: &[(&str, &Path)],
        on_path: &[PathBuf],
    ) -> Result<MenuJava, NoJava> {
        let path_var = std::env::join_paths(on_path).unwrap();
        let registry = |key: &str, value: &str| {
            let hit = registered.iter().find(|(named, _)| *named == key && value == HOME_VALUE);
            hit.map(|(_, folder)| folder.to_str().unwrap().to_string())
        };
        find_menu_java(settings, host, Some(path_var.as_os_str()), &registry)
    }

    fn find(settings: &Settings, registered: &[(&str, &Path)], on_path: &[PathBuf]) -> Result<MenuJava, NoJava> {
        find_judged(settings, &TestHost(vec![]), registered, on_path)
    }

    fn java(home: &Path, version: &str, found: Found) -> Result<MenuJava, NoJava> {
        Ok(MenuJava { home: real_path(home).unwrap(), version: version.to_string(), found })
    }

    #[test]
    fn the_registrys_runtime_is_found() {
        let root = temp_dir("menu-java-registry");
        let home = runtime(&root, "jre1.8.0_471", Some("1.8.0_471"));
        let found = find(&Settings::default(), &[(JRE_KEY, &home)], &[]);
        assert_eq!(found, java(&home, "1.8.0_471", Found::InstallFolder));
    }

    #[test]
    fn a_kit_of_java_8_gives_its_jre_folder_as_the_home() {
        let root = temp_dir("menu-java-kit");
        let top = kit(&root, "jdk1.8.0_471", "1.8.0_471");
        let found = find(&Settings::default(), &[(JDK_KEY, &top)], &[]);
        assert_eq!(found, java(&top.join("jre"), "1.8.0_471", Found::InstallFolder));
        // The `jre` folder's own programs lead to the same home, and the version is still the kit's.
        let program = put_program(&top.join("jre"));
        assert_eq!(find(&named(&program), &[], &[]), java(&top.join("jre"), "1.8.0_471", Found::Settings));
    }

    #[test]
    fn a_newer_java_named_in_settings_is_refused_with_its_version() {
        let root = temp_dir("menu-java-newer");
        let newer = runtime(&root, "jdk-17", Some("17.0.9"));
        let good = runtime(&root, "jre8", Some("1.8.0_471"));
        let program = newer.join("bin").join(exe_name(Tool::Java));
        let found = find(&named(&program), &[(JRE_KEY, &good)], &[good.join("bin")]);
        assert_eq!(found, Err(NoJava::Other("17.0.9".to_string())));
        // A newer Java that is also 32-bit is refused for its version.
        put_jvm(&newer, X86);
        assert_eq!(find(&named(&program), &[], &[]), Err(NoJava::Other("17.0.9".to_string())));
    }

    #[test]
    fn a_setting_that_names_java_8_wins() {
        let root = temp_dir("menu-java-setting");
        let chosen = runtime(&root, "chosen", Some("1.8.0_100"));
        let newer = runtime(&root, "newer", Some("1.8.0_471"));
        // Without the suffix, as `find_tool` takes a named program on Windows.
        let program = chosen.join("bin").join("java");
        let host = TestHost(vec![chosen.join("bin"), program.clone()]);
        let found = find_judged(&named(&program), &host, &[(JRE_KEY, &newer)], &[newer.join("bin")]);
        assert_eq!(found, java(&chosen, "1.8.0_100", Found::Settings));
        let missing = root.join("nowhere").join("bin").join("java");
        assert_eq!(find(&named(&missing), &[(JRE_KEY, &newer)], &[]), Err(NoJava::None));
    }

    #[test]
    fn a_blank_setting_counts_as_not_set() {
        let root = temp_dir("menu-java-blank");
        let home = runtime(&root, "jre8", Some("1.8.0_471"));
        for blank in ["", "  "] {
            let found = find(&named(Path::new(blank)), &[(JRE_KEY, &home)], &[]);
            assert_eq!(found, java(&home, "1.8.0_471", Found::InstallFolder));
        }
    }

    #[test]
    fn a_32_bit_java_8_is_refused() {
        let root = temp_dir("menu-java-32");
        let home = runtime(&root, "jre8", Some("1.8.0_471"));
        put_jvm(&home, X86);
        assert_eq!(find(&Settings::default(), &[(JRE_KEY, &home)], &[]), Err(NoJava::NotSixtyFour));
        // A virtual machine with no header that can be read is not known to be 64-bit.
        fs::write(jvm(&home), b"MZ").unwrap();
        assert_eq!(find(&Settings::default(), &[(JRE_KEY, &home)], &[]), Err(NoJava::NotSixtyFour));
    }

    #[test]
    fn a_home_without_a_release_file_counts_only_from_the_registry() {
        let root = temp_dir("menu-java-no-release");
        let home = runtime(&root, "jre8", None);
        let program = home.join("bin").join(exe_name(Tool::Java));
        let found = find(&Settings::default(), &[(JRE_KEY, &home)], &[]);
        assert_eq!(found, java(&home, "1.8", Found::InstallFolder));
        assert_eq!(find(&named(&program), &[], &[]), Err(NoJava::NoVersion));
        assert_eq!(find(&Settings::default(), &[], &[home.join("bin")]), Err(NoJava::NoVersion));
        // A `release` file that says no version is as none.
        fs::write(home.join("release"), "OS_ARCH=\"amd64\"\n").unwrap();
        assert_eq!(find(&named(&program), &[], &[]), Err(NoJava::NoVersion));
        // Nor is one over the size bound read.
        fs::write(home.join("release"), format!("JAVA_VERSION=\"1.8.0_471\"\n{}", "x".repeat(64 * 1024))).unwrap();
        assert_eq!(find(&named(&program), &[], &[]), Err(NoJava::NoVersion));
    }

    #[test]
    fn a_version_is_read_without_quotes_and_bounded() {
        let root = temp_dir("menu-java-version");
        let home = runtime(&root, "jre8", None);
        let settings = named(&home.join("bin").join(exe_name(Tool::Java)));
        fs::write(home.join("release"), "JAVA_VERSION=1.8.0_471\r\n").unwrap();
        assert_eq!(find(&settings, &[], &[]), java(&home, "1.8.0_471", Found::Settings));
        put_release(&home, &format!("21\u{7}\u{e9}{}", "x".repeat(40)));
        assert_eq!(find(&settings, &[], &[]), Err(NoJava::Other(format!("21{}", "x".repeat(30)))));
        // A Java 8 whose version could not be written into a plan file or a map is not taken.
        for odd in ["1.8.", "1.8.0_471\u{e9}", "1.8.0_47111111111111111111111111111"] {
            put_release(&home, odd);
            assert_eq!(find(&settings, &[], &[]), Err(NoJava::NoVersion), "{odd}");
        }
    }

    #[test]
    fn a_pointer_on_path_outside_a_home_is_not_taken() {
        let root = temp_dir("menu-java-pointer");
        // A folder that is not named `bin`, though its parent is a good home.
        let home = runtime(&root, "home", Some("1.8.0_471"));
        let pointer = home.join("javapath");
        // A `bin` whose parent holds no virtual machine.
        let bare = root.join("bare");
        for folder in [&pointer, &bare.join("bin")] {
            fs::create_dir_all(folder).unwrap();
            fs::write(folder.join(exe_name(Tool::Java)), b"x").unwrap();
        }
        put_release(&bare, "1.8.0_471");
        assert_eq!(find(&Settings::default(), &[], &[pointer.clone(), bare.join("bin")]), Err(NoJava::None));
        // A setting that names such a program says so.
        assert_eq!(find(&named(&bare.join("bin").join(exe_name(Tool::Java))), &[], &[]), Err(NoJava::NoVersion));
    }

    #[test]
    fn a_path_folder_the_user_can_write_is_skipped() {
        let root = real_path(&temp_dir("menu-java-writable")).unwrap();
        let home = runtime(&root, "jre8", Some("1.8.0_471"));
        let bin = home.join("bin");
        for writable in [bin.clone(), bin.join(exe_name(Tool::Java))] {
            let found = find_judged(&Settings::default(), &TestHost(vec![writable]), &[], &[bin.clone()]);
            assert_eq!(found, Err(NoJava::None));
        }
        assert_eq!(find(&Settings::default(), &[], &[bin]), java(&home, "1.8.0_471", Found::Path));
    }

    /// What decides which Java runs is judged too, not the `PATH` folder and its program alone.
    #[test]
    fn a_path_candidate_with_a_writable_home_is_skipped() {
        let root = real_path(&temp_dir("menu-java-writable-home")).unwrap();
        let top = kit(&root, "jdk-8", "1.8.0_514");
        let jre = top.join("jre");
        let other = runtime(&root, "jre8", Some("1.8.0_471"));
        let both = [top.join("bin"), other.join("bin")];
        let passed_over = |writable: PathBuf| {
            let host = TestHost(vec![writable.clone()]);
            let found = find_judged(&Settings::default(), &host, &[], &both);
            assert_eq!(found, java(&other, "1.8.0_471", Found::Path), "{writable:?}");
            let alone = find_judged(&Settings::default(), &host, &[], &both[..1]);
            assert_eq!(alone, Err(NoJava::None), "{writable:?}");
        };
        let server = jre.join("bin").join("server");
        for writable in [jre.clone(), jre.join("bin"), server, jvm(&jre), top.clone(), top.join("release")] {
            passed_over(writable);
        }
        // A `release` in the home itself is judged as the kit's is, and the kit's folder then says nothing.
        put_release(&jre, "1.8.0_514");
        passed_over(jre.join("release"));
        let found = find_judged(&Settings::default(), &TestHost(vec![top.clone()]), &[], &both[..1]);
        assert_eq!(found, java(&jre, "1.8.0_514", Found::Path));
        // The registry's keys and the setting are not judged.
        let host = TestHost(vec![jre.clone(), jvm(&jre)]);
        let found = find_judged(&Settings::default(), &host, &[(JDK_KEY, &top)], &[]);
        assert_eq!(found, java(&jre, "1.8.0_514", Found::InstallFolder));
        let found = find_judged(&named(&top.join("bin").join(exe_name(Tool::Java))), &host, &[], &[]);
        assert_eq!(found, java(&jre, "1.8.0_514", Found::Settings));
    }

    #[test]
    fn a_path_folder_is_judged_as_the_folder_behind_its_links() {
        let root = real_path(&temp_dir("menu-java-linked-bin")).unwrap();
        let home = runtime(&root, "jre8", Some("1.8.0_471"));
        let link = root.join("shortcut");
        if !link_dir(&home.join("bin"), &link) {
            return;
        }
        let on_path = [link];
        assert_eq!(find(&Settings::default(), &[], &on_path), java(&home, "1.8.0_471", Found::Path));
        let host = TestHost(vec![home.join("bin")]);
        assert_eq!(find_judged(&Settings::default(), &host, &[], &on_path), Err(NoJava::None));
    }

    #[test]
    fn a_kit_whose_jre_is_a_link_still_says_its_version() {
        let root = real_path(&temp_dir("menu-java-linked-jre")).unwrap();
        let elsewhere = root.join("elsewhere").join("runtime");
        put_jvm(&elsewhere, X64);
        put_program(&elsewhere);
        let top = root.join("jdk-8");
        put_program(&top);
        put_release(&top, "1.8.0_514");
        if !link_dir(&elsewhere, &top.join("jre")) {
            return;
        }
        let found = find(&Settings::default(), &[], &[top.join("bin")]);
        assert_eq!(found, java(&elsewhere, "1.8.0_514", Found::Path));
        let program = top.join("jre").join("bin").join(exe_name(Tool::Java));
        assert_eq!(find(&named(&program), &[], &[]), java(&elsewhere, "1.8.0_514", Found::Settings));
    }

    #[test]
    fn a_release_that_says_only_1_8_says_no_version() {
        let root = temp_dir("menu-java-bare-version");
        let home = runtime(&root, "jre8", Some("1.8"));
        let program = home.join("bin").join(exe_name(Tool::Java));
        assert_eq!(find(&named(&program), &[], &[]), Err(NoJava::NoVersion));
        let found = find(&Settings::default(), &[(JRE_KEY, &home)], &[]);
        assert_eq!(found, java(&home, "1.8", Found::InstallFolder));
    }

    #[test]
    fn a_registry_candidate_that_fails_does_not_hide_one_on_path() {
        let root = temp_dir("menu-java-registry-fails");
        let small = runtime(&root, "small", Some("1.8.0_471"));
        put_jvm(&small, X86);
        let good = runtime(&root, "good", Some("1.8.0_100"));
        let found = find(&Settings::default(), &[(JRE_KEY, &small)], &[good.join("bin")]);
        assert_eq!(found, java(&good, "1.8.0_100", Found::Path));
    }

    #[test]
    fn of_two_registry_keys_with_one_update_the_runtimes_wins() {
        let root = temp_dir("menu-java-two-keys");
        let jre = runtime(&root, "jre1.8.0_471", Some("1.8.0_471"));
        let top = kit(&root, "jdk1.8.0_471", "1.8.0_471");
        let found = find(&Settings::default(), &[(JDK_KEY, &top), (JRE_KEY, &jre)], &[]);
        assert_eq!(found, java(&jre, "1.8.0_471", Found::InstallFolder));
    }

    #[test]
    fn a_home_is_handed_on_as_its_real_path() {
        let root = temp_dir("menu-java-real");
        let home = runtime(&root, "home", Some("1.8.0_471"));
        fs::create_dir_all(root.join("x")).unwrap();
        let roundabout = root.join("x").join("..").join("home");
        let found = find(&Settings::default(), &[(JRE_KEY, &roundabout)], &[]).unwrap();
        assert_eq!(found.home, real_path(&home).unwrap());
        assert!(!found.home.components().any(|part| part.as_os_str() == ".."), "{:?}", found.home);
    }

    #[test]
    fn no_java_at_all_says_so() {
        let root = temp_dir("menu-java-none");
        assert_eq!(find(&Settings::default(), &[], &[]), Err(NoJava::None));
        assert_eq!(find_menu_java(&Settings::default(), &TestHost(vec![]), None, &|_, _| None), Err(NoJava::None));
        // A registry value that leads nowhere, or is not absolute, is no candidate.
        let registered: [(&str, &Path); 2] = [(JRE_KEY, &root.join("gone")), (JDK_KEY, Path::new("relative"))];
        assert_eq!(find(&Settings::default(), &registered, &[]), Err(NoJava::None));
    }

    #[test]
    fn a_default_temurin_installation_is_found_on_path_alone() {
        let root = temp_dir("menu-java-temurin");
        let top = kit(&root, "jdk-8.0.514.7-hotspot", "1.8.0_514");
        let found = find(&Settings::default(), &[], &[top.join("bin")]);
        assert_eq!(found, java(&top.join("jre"), "1.8.0_514", Found::Path));
    }

    #[test]
    fn the_newest_update_of_two_wins() {
        let root = temp_dir("menu-java-newest");
        let registered = runtime(&root, "jre1.8.0_471", Some("1.8.0_471"));
        let top = kit(&root, "jdk-8", "1.8.0_514");
        let find = || find(&Settings::default(), &[(JRE_KEY, &registered)], &[top.join("bin")]);
        assert_eq!(find(), java(&top.join("jre"), "1.8.0_514", Found::Path));
        put_release(&top, "1.8.0_471");
        assert_eq!(find(), java(&registered, "1.8.0_471", Found::InstallFolder));
        // A newer one that fails its check does not hide one that passes.
        put_release(&top, "1.8.0_514");
        put_jvm(&top.join("jre"), X86);
        assert_eq!(find(), java(&registered, "1.8.0_471", Found::InstallFolder));
    }

    #[test]
    fn when_none_passes_the_first_candidates_reason_is_given() {
        let root = temp_dir("menu-java-reason");
        let small = runtime(&root, "small", Some("1.8.0_471"));
        put_jvm(&small, X86);
        let newer = runtime(&root, "newer", Some("21.0.1"));
        let on_path = [newer.join("bin")];
        let found = find(&Settings::default(), &[(JRE_KEY, &small)], &on_path);
        assert_eq!(found, Err(NoJava::NotSixtyFour));
        assert_eq!(find(&Settings::default(), &[], &on_path), Err(NoJava::Other("21.0.1".to_string())));
    }

    #[test]
    fn the_sentences_are_exact() {
        assert_eq!(NoJava::None.sentence(), "no Java 8 was found: no Java was found");
        assert_eq!(NoJava::Other("17.0.9".to_string()).sentence(), "no Java 8 was found: found Java 17.0.9");
        assert_eq!(NoJava::NotSixtyFour.sentence(), "no Java 8 was found: the Java 8 found is not 64-bit");
        assert_eq!(NoJava::NoVersion.sentence(), "no Java 8 was found: the Java found does not say its version");
    }
}
