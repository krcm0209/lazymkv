//! `lazymkvctl setup check` (the installer's design, part 5.6): why lazymkv can't be installed or removed here, asked
//! before anything is changed, and `setup who`: the name of the user that it asks about. Pure over `SetupPc`, but for
//! the file with the last version in the data folder.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::time::Duration;

use lazymkv_core::new_version::{is_older, LAST_VERSION_FILE};
use lazymkv_platform::setup::{AccountName, SetupPc, TaskThere, WindowsKind};
use lazymkv_platform::tasks::DATA_OF_ITS_OWN;

/// The first build of Windows 11 (IC-4).
const WINDOWS_11: u32 = 22_000;
/// Windows' own word for an x64 processor.
const X64: &str = "AMD64";
/// What Setup puts into lazymkv's folder.
const PROGRAM_FOLDERS: [&str; 4] = ["bin", "resources", "menu-runtime", "licenses"];
/// How much of `LAST_VERSION_FILE` is read, in bytes. The engine writes a version of 40 at most.
const MOST_VERSION: u64 = 64;
/// How often that file is tried again when it can't be read: for a second in all.
const MORE_TRIES: u32 = 20;
/// How long after each time.
const TRY_AGAIN: Duration = Duration::from_millis(50);

/// Why the version `this` can't be installed: the first reason in the order of the design's part 5.6. `installed` is
/// the version that Windows' list of apps names (TS-R18). Err is the sentence for the user.
pub(crate) fn check(pc: &dyn SetupPc, this: &str, installed: Option<&str>) -> Result<(), String> {
    has_rights(pc)?;
    right_windows(&pc.windows())?;
    let user = user_account(pc)?;
    if let Some(other) = pc.signed_in_sid().filter(|sid| *sid != user) {
        return Err(format!(
            "lazymkv has to be installed by the account that uses it, and that account has to be an administrator. \
             You are signed in as {} and gave the password of {}.",
            shown(pc, &other),
            shown(pc, &user)
        ));
    }
    let tasks = tasks(pc)?;
    if let Some(owner) = other_owner(pc, &user, &tasks) {
        return Err(format!("lazymkv is installed for {owner}. Sign in as {owner} and remove it there first."));
    }
    if tasks.iter().any(|task| task.other_data_folder) {
        return Err(DATA_OF_ITS_OWN.to_string());
    }
    if let Some(folder) = pc.program_folder() {
        no_ordinary_program_can_change(pc, &folder)?;
    }
    let data = pc.data_folder();
    if let Some(folder) = &data {
        pc.look_at_folder(folder).map_err(|detail| {
            format!(
                "lazymkv can't use its data folder. {detail}. Stop lazymkv if it runs, rename the folder {}, then run \
                 Setup again. lazymkv makes a new folder, without your settings and your list of discs.",
                folder.display()
            )
        })?;
    }
    let last = data.and_then(|folder| last_version(&folder, &|time| pc.pause(time)));
    not_older(this, installed, last.as_deref())
}

/// Why lazymkv can't be removed: it asks two things only, since what else is wrong with an installation is no reason
/// to keep it (TS-R16).
pub(crate) fn check_removal(pc: &dyn SetupPc) -> Result<(), String> {
    has_rights(pc)?;
    let user = user_account(pc)?;
    match other_owner(pc, &user, &tasks(pc)?) {
        Some(owner) => Err(format!("lazymkv is installed for {owner}. Sign in as {owner} and remove it there.")),
        None => Ok(()),
    }
}

/// The name of the user of this program, which is never that of the hidden account of Administrator protection
/// (AP-R15). Err is the sentence that says why there is none.
pub(crate) fn who(pc: &dyn SetupPc) -> Result<String, String> {
    match pc.account(&user_account(pc)?) {
        AccountName::Named(name) => Ok(name),
        AccountName::Gone | AccountName::Unknown => Err(no_account("it has no name")),
    }
}

fn has_rights(pc: &dyn SetupPc) -> Result<(), String> {
    if pc.raised() {
        Ok(())
    } else {
        Err("Setup needs administrator rights.".to_string())
    }
}

/// What Windows did not say is no reason to refuse.
fn right_windows(windows: &WindowsKind) -> Result<(), String> {
    let old = windows.build.is_some_and(|build| build < WINDOWS_11);
    let other = windows.processor.as_ref().is_some_and(|processor| processor != X64);
    if old || other {
        return Err("lazymkv needs Windows 11 on a PC with an x64 processor.".to_string());
    }
    Ok(())
}

/// The user of this program, who with Administrator protection is not the account that it runs as.
fn user_account(pc: &dyn SetupPc) -> Result<String, String> {
    pc.user_sid().map_err(|detail| no_account(&detail))
}

fn no_account(detail: &str) -> String {
    format!("Windows did not say which account this is: {detail}")
}

fn tasks(pc: &dyn SetupPc) -> Result<Vec<TaskThere>, String> {
    pc.tasks().map_err(|detail| format!("Windows did not say which tasks there are: {detail}"))
}

/// The account as a sentence names it: by its number when Windows gives no name.
fn shown(pc: &dyn SetupPc, sid: &str) -> String {
    match pc.account(sid) {
        AccountName::Named(name) => name,
        AccountName::Gone | AccountName::Unknown => sid.to_string(),
    }
}

/// The account that one of `tasks` belongs to, when it is not `user` and Windows does not say that it is gone (TS-R15).
fn other_owner(pc: &dyn SetupPc, user: &str, tasks: &[TaskThere]) -> Option<String> {
    let mut users = tasks.iter().filter_map(|task| task.user_sid.as_deref());
    users.find(|sid| *sid != user && pc.account(sid) != AccountName::Gone).map(|sid| shown(pc, sid))
}

/// lazymkv's programs run with raised rights, so nobody without them may change `folder` or what Setup puts there.
fn no_ordinary_program_can_change(pc: &dyn SetupPc, folder: &Path) -> Result<(), String> {
    let below = PROGRAM_FOLDERS.iter().map(|name| folder.join(name));
    let mut paths = std::iter::once(folder.to_path_buf()).chain(below);
    match paths.find(|path| pc.ordinary_may_change(path)) {
        Some(path) => Err(format!(
            "An ordinary program can change {}, so lazymkv can't be installed there. Rename the folder {}, then run \
             Setup again.",
            path.display(),
            folder.display()
        )),
        None => Ok(()),
    }
}

/// The version that used the data folder `folder` last, as its file says. Another program can hold the file for a
/// moment, so one that can't be read is tried again after a `pause`. None when there is no such file, or when it can't
/// be read then either.
fn last_version(folder: &Path, pause: &dyn Fn(Duration)) -> Option<String> {
    let file = folder.join(LAST_VERSION_FILE);
    for _ in 0..MORE_TRIES {
        match read_version(&file) {
            Ok(version) => return Some(version),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
            Err(_) => pause(TRY_AGAIN),
        }
    }
    read_version(&file).ok()
}

fn read_version(file: &Path) -> io::Result<String> {
    let mut text = String::new();
    File::open(file)?.take(MOST_VERSION).read_to_string(&mut text)?;
    Ok(text.trim().to_string())
}

/// Err when `this` is older than one of the two others. It names the newer one of them.
fn not_older(this: &str, installed: Option<&str>, last: Option<&str>) -> Result<(), String> {
    let mut newest = this;
    for there in [installed, last].into_iter().flatten() {
        if is_older(newest, there) {
            newest = there;
        }
    }
    if newest == this {
        return Ok(());
    }
    Err(format!("lazymkv {newest} was here before. This is {this}, and it may not be able to read your settings."))
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::fs;
    use std::path::PathBuf;

    use lazymkv_core::testsupport::Scratch;
    use lazymkv_platform::fakes::FakePc;
    use lazymkv_platform::setup::AccountName::{Gone, Named, Unknown};

    use super::*;

    const ADA: &str = FakePc::ADA;
    const JUERGEN: &str = FakePc::JUERGEN;

    thread_local! {
        /// The folders of `with_folders`, which go when the test's thread ends.
        static FOLDERS: RefCell<Vec<Scratch>> = const { RefCell::new(Vec::new()) };
    }

    fn fresh() -> FakePc {
        FakePc::fresh(&std::env::temp_dir().join("lazymkv-test-no-such-folder"))
    }

    /// `fresh` with both of lazymkv's folders, and `last_version` in the file of the data folder.
    fn with_folders(last_version: &str) -> FakePc {
        let scratch = Scratch::new("ctl-setup-check");
        let pc = FakePc::fresh(&scratch.0);
        for folder in [&pc.program_folder, &pc.data_folder] {
            fs::create_dir_all(folder.as_ref().unwrap()).unwrap();
        }
        fs::write(pc.data_folder.as_ref().unwrap().join("last-version.txt"), last_version).unwrap();
        FOLDERS.with_borrow_mut(|folders| folders.push(scratch));
        pc
    }

    fn task(name: &str, user_sid: &str) -> TaskThere {
        TaskThere {
            name: format!(r"lazymkv\{name}"),
            user_sid: Some(user_sid.to_string()),
            other_data_folder: false,
        }
    }

    /// The tasks belong to the account `sid`, of which Windows says `name`.
    fn with_task_of(sid: &str, name: AccountName) -> FakePc {
        let mut pc = FakePc { tasks: Ok(vec![task("engine", sid), task("app", sid)]), ..fresh() };
        pc.accounts.insert(sid.to_string(), name);
        pc
    }

    fn refused(sentence: &str) -> Result<(), String> {
        Err(sentence.to_string())
    }

    #[test]
    fn a_fresh_pc_and_an_update_pass() {
        assert_eq!(check(&fresh(), "0.2.0", None), Ok(()));
        let pc = FakePc { tasks: Ok(vec![task("engine", ADA), task("app", ADA)]), ..with_folders("0.1.0\n") };
        assert_eq!(check(&pc, "0.2.0", Some("0.1.0")), Ok(()));
        assert_eq!(check(&pc, "0.1.0", Some("0.1.0")), Ok(()), "a repair");
        assert_eq!(check_removal(&pc), Ok(()));
        assert_eq!(check_removal(&fresh()), Ok(()));
    }

    #[test]
    fn without_administrator_rights_nothing_is_installed_or_removed() {
        let pc = FakePc { raised: false, ..fresh() };
        assert_eq!(check(&pc, "0.2.0", None), refused("Setup needs administrator rights."));
        assert_eq!(check_removal(&pc), refused("Setup needs administrator rights."));
    }

    /// IC-4: 22000 is the first build of Windows 11.
    #[test]
    fn only_windows_11_on_an_x64_processor_will_do() {
        let on = |build: Option<u32>, processor: Option<&str>| {
            let windows = WindowsKind { build, processor: processor.map(str::to_string) };
            FakePc { windows, ..fresh() }
        };
        let sentence = refused("lazymkv needs Windows 11 on a PC with an x64 processor.");
        for (build, processor, expected) in [
            (Some(19_045), Some("AMD64"), &sentence),
            (Some(21_999), None, &sentence),
            (Some(26_100), Some("ARM64"), &sentence),
            (None, Some("x86"), &sentence),
            (Some(22_000), Some("AMD64"), &Ok(())),
            (Some(26_100), None, &Ok(())),
            (None, None, &Ok(())),
        ] {
            let pc = on(build, processor);
            assert_eq!(&check(&pc, "0.2.0", None), expected, "{build:?} {processor:?}");
            assert_eq!(check_removal(&pc), Ok(()), "TS-R16");
        }
    }

    #[test]
    fn another_account_at_the_desktop_is_refused() {
        let pc = FakePc { signed_in: Some(JUERGEN.into()), ..fresh() };
        let expected = "lazymkv has to be installed by the account that uses it, and that account has to be an \
                        administrator. You are signed in as Jürgen and gave the password of Ada.";
        assert_eq!(check(&pc, "0.2.0", None), refused(expected));
        assert_eq!(check_removal(&pc), Ok(()), "TS-R16");
        // Review Focus 1: over SSH nobody is signed in in this session.
        assert_eq!(check(&FakePc { signed_in: None, ..fresh() }, "0.2.0", None), Ok(()));
    }

    #[test]
    fn administrator_protection_is_no_reason_to_refuse() {
        assert_eq!(check(&fresh().protected(), "0.2.0", None), Ok(()));
        // Review Focus 1: installed before the protection was switched on.
        let pc = FakePc { tasks: Ok(vec![task("engine", ADA), task("app", ADA)]), ..with_folders("0.1.0\n") };
        let pc = pc.protected();
        assert_eq!(check(&pc, "0.2.0", Some("0.1.0")), Ok(()));
        assert_eq!(check_removal(&pc), Ok(()));
    }

    /// Review Focus 3.
    #[test]
    fn no_sentence_names_the_hidden_account() {
        let pc = FakePc { signed_in: Some(JUERGEN.into()), ..fresh() }.protected();
        let expected = "lazymkv has to be installed by the account that uses it, and that account has to be an \
                        administrator. You are signed in as Jürgen and gave the password of Ada.";
        assert_eq!(check(&pc, "0.2.0", None), refused(expected));
    }

    #[test]
    fn an_account_that_is_not_known_passes_no_check() {
        let pc = FakePc { user: Err("no token".into()), ..fresh() };
        let sentence = refused("Windows did not say which account this is: no token");
        assert_eq!(check(&pc, "0.2.0", None), sentence);
        assert_eq!(check_removal(&pc), sentence);
    }

    #[test]
    fn tasks_of_another_account_are_refused_while_it_exists() {
        for (name, shown) in [(Named("Jürgen".into()), Some("Jürgen")), (Unknown, Some(JUERGEN)), (Gone, None)] {
            let pc = with_task_of(JUERGEN, name);
            let begin = shown.map(|a| format!("lazymkv is installed for {a}. Sign in as {a} and remove it there"));
            assert_eq!(check(&pc, "0.2.0", None).err(), begin.as_ref().map(|begin| format!("{begin} first.")));
            assert_eq!(check_removal(&pc).err(), begin.map(|begin| format!("{begin}.")));
        }
        // One of them is enough, and a task that names nobody is nobody else's.
        let nobody = TaskThere { user_sid: None, ..task("app", ADA) };
        let pc = FakePc { tasks: Ok(vec![task("app", ADA), task("engine", JUERGEN)]), ..fresh() };
        assert!(check(&pc, "0.2.0", None).is_err_and(|sentence| sentence.contains("Jürgen")));
        assert_eq!(check(&FakePc { tasks: Ok(vec![nobody]), ..fresh() }, "0.2.0", None), Ok(()));
    }

    #[test]
    fn tasks_that_could_not_be_read_are_refused() {
        // Windows' own answer for a task whose rights leave out administrators.
        let pc = FakePc { tasks: Err("GetTask failed with 0x80070005".into()), ..fresh() };
        let sentence = refused("Windows did not say which tasks there are: GetTask failed with 0x80070005");
        assert_eq!(check(&pc, "0.2.0", None), sentence);
        assert_eq!(check_removal(&pc), sentence);
    }

    #[test]
    fn an_earlier_task_with_a_data_folder_is_refused() {
        let earlier = TaskThere { name: "lazymkv-engine".into(), other_data_folder: true, ..task("engine", ADA) };
        let pc = FakePc { tasks: Ok(vec![task("app", ADA), earlier]), ..fresh() };
        assert_eq!(check(&pc, "0.2.0", None), refused(DATA_OF_ITS_OWN));
        assert_eq!(check_removal(&pc), Ok(()), "TS-R16");
    }

    #[test]
    fn a_program_folder_that_an_ordinary_program_can_change_is_refused() {
        for below in ["", "bin", "resources", "menu-runtime", "licenses"] {
            let mut pc = with_folders("0.1.0\n");
            let folder = pc.program_folder.clone().unwrap();
            let path = if below.is_empty() { folder.clone() } else { folder.join(below) };
            pc.changeable.push(path.clone());
            let sentence = format!(
                "An ordinary program can change {}, so lazymkv can't be installed there. Rename the folder {}, then \
                 run Setup again.",
                path.display(),
                folder.display()
            );
            assert_eq!(check(&pc, "0.2.0", None), Err(sentence), "{below}");
            assert_eq!(check_removal(&pc), Ok(()), "TS-R16");
        }
        let mut pc = fresh();
        pc.changeable.push(PathBuf::from("elsewhere"));
        assert_eq!(check(&pc, "0.2.0", None), Ok(()));
    }

    #[test]
    fn a_data_folder_that_the_engine_would_refuse_is_refused() {
        let pc = FakePc { data_look: Err("D is a link".into()), ..with_folders("0.1.0\n") };
        let sentence = format!(
            "lazymkv can't use its data folder. D is a link. Stop lazymkv if it runs, rename the folder {}, then run \
             Setup again. lazymkv makes a new folder, without your settings and your list of discs.",
            pc.data_folder.as_ref().unwrap().display()
        );
        assert_eq!(check(&pc, "0.2.0", None), Err(sentence));
        assert_eq!(check_removal(&pc), Ok(()), "TS-R16");
    }

    #[test]
    fn an_older_version_is_refused_over_a_newer_one() {
        let over = |newer: &str, this: &str| {
            Err(format!(
                "lazymkv {newer} was here before. This is {this}, and it may not be able to read your settings."
            ))
        };
        let sentence = |newer: &str| over(newer, "0.1.0");
        assert_eq!(check(&fresh(), "0.1.0", Some("0.2.0")), sentence("0.2.0"));
        assert_eq!(check(&with_folders("0.3.0\n"), "0.1.0", None), sentence("0.3.0"), "after a removal");
        for (last, installed) in [("0.3.0\n", "0.2.0"), ("0.2.0\n", "0.3.0")] {
            let said = check(&with_folders(last), "0.1.0", Some(installed));
            assert_eq!(said, sentence("0.3.0"), "the newest of the two");
        }
        assert_eq!(check(&with_folders("0.1.0\n"), "0.1.0-rc.1", None), over("0.1.0", "0.1.0-rc.1"));
        for (this, there) in [("0.1.0-rc.1", "0.1.0-rc.1"), ("0.1.0-rc.2", "0.1.0-rc.1"), ("0.1.0", "0.1.0-rc.1")] {
            let pc = with_folders(&format!("{there}\n"));
            assert_eq!(check(&pc, this, None), Ok(()), "the stranger's test: {this} over {there}");
        }
        for unknown in ["0.0.0\n", "unknown\n", ""] {
            assert_eq!(check(&with_folders(unknown), "0.1.0", None), Ok(()), "{unknown:?}");
            assert_eq!(check(&fresh(), "0.1.0", Some(unknown)), Ok(()), "{unknown:?}");
        }
        assert_eq!(check(&with_folders("0.3.0\n"), "0.0.0", None), Ok(()), "TS-R18");
        assert_eq!(check_removal(&with_folders("0.3.0\n")), Ok(()), "TS-R16");
    }

    /// Another program can hold the file for a moment. A folder in its place can't be read on any system.
    #[test]
    fn a_last_version_that_can_not_be_read_is_tried_again_for_a_second() {
        let pc = with_folders("");
        let folder = pc.data_folder.clone().unwrap();
        let file = folder.join("last-version.txt");
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        assert_eq!(check(&pc, "0.2.0", None), Ok(()));
        assert_eq!(pc.now(), Duration::from_secs(1));
        // The file comes free.
        let pauses = Cell::new(0);
        let pause = |time: Duration| {
            assert_eq!(time, Duration::from_millis(50));
            pauses.set(pauses.get() + 1);
            if pauses.get() == 20 {
                fs::remove_dir(&file).unwrap();
                fs::write(&file, "0.3.0\n").unwrap();
            }
        };
        assert_eq!(last_version(&folder, &pause), Some("0.3.0".to_string()));
        assert_eq!(pauses.get(), 20);
        // No file is no reason to wait.
        fs::remove_file(&file).unwrap();
        assert_eq!(check(&pc, "0.2.0", None), Ok(()));
        assert_eq!(pc.now(), Duration::from_secs(1));
    }

    /// The file is no longer than a version, so what follows its beginning is not read.
    #[test]
    fn only_the_beginning_of_the_last_versions_file_is_read() {
        let long = |spaces: usize| format!("0.3.0{}x", " ".repeat(spaces));
        assert!(check(&with_folders(&long(59)), "0.1.0", None).is_err(), "the x is the 65th byte");
        assert_eq!(check(&with_folders(&long(58)), "0.1.0", None), Ok(()), "the x is the 64th byte");
    }

    /// Each PC has the reason of its row and all that follow, so the sentence is that of the first one (the design's
    /// 5.6).
    #[test]
    fn of_several_reasons_the_first_one_is_said() {
        let mut pc = with_folders("0.3.0\n");
        let mut reasons = Vec::new();
        let mut note = |pc: &FakePc| reasons.push(check(pc, "0.1.0", None).unwrap_err());
        note(&pc);
        pc.data_look = Err("D is a link".into());
        note(&pc);
        pc.changeable.push(pc.program_folder.clone().unwrap());
        note(&pc);
        let earlier = TaskThere { other_data_folder: true, ..task("engine", ADA) };
        pc.tasks = Ok(vec![earlier.clone()]);
        note(&pc);
        pc.tasks = Ok(vec![earlier, task("app", JUERGEN)]);
        note(&pc);
        pc.signed_in = Some(JUERGEN.into());
        note(&pc);
        pc.windows.build = Some(19_045);
        note(&pc);
        pc.raised = false;
        note(&pc);
        let begins = ["lazymkv 0.3.0 was", "lazymkv can't use", "An ordinary program", "This PC starts",
            "lazymkv is installed for", "lazymkv has to be", "lazymkv needs", "Setup needs"];
        assert_eq!(reasons.len(), begins.len());
        for (reason, begin) in reasons.iter().zip(begins) {
            assert!(reason.starts_with(begin), "{begin}: {reason}");
        }
    }
}
