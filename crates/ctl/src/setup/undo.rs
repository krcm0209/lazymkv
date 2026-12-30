//! `lazymkvctl setup undo` (the installer's design, part 5.7): takes away what the uninstaller can't take away itself,
//! which is what agent mode set up, the stored passwords and lazymkv's two folders in `C:\ProgramData`. It deletes a
//! user's data, so it goes by the names of `lazymkv_core::data_folder` alone, never by what it finds, and it leaves the
//! folders that the user chose for movies, shows and rips. Below the user's own folder this program deletes nothing:
//! there it starts `menu-remove` with the user's own rights. With Administrator protection the user has a store of
//! passwords of their own, which `setup forget` empties, started in the same way.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use lazymkv_core::data_folder::{APP_FILES, DATA_FILES, DATA_FOLDERS};
use lazymkv_core::settings::{configured_root, is_absolute_root, own_folder, OwnFolder};
use lazymkv_platform::setup::{HeldFolder, Running, SetupPc};
use lazymkv_platform::shares::{host_of, CREDENTIAL_PREFIX};
use lazymkv_platform::TEMP_SUFFIX;
use serde_json::{Map, Value};

use crate::menu_remove::{
    why, LAUNCHER_CHANGEABLE, LOCK_LEFT, NOT_TAKEN_DOWN, NO_LAUNCHER, NO_WORK_FOLDER, RUNS_DIR, USER_LOCK, WORK_DIR,
};

/// How long a program that is started as the user may take.
const MOST: Duration = Duration::from_secs(120);
/// The user's own folder as a line names it when it is not known. Windows' Explorer understands it.
const USER_FOLDER: &str = r"%LOCALAPPDATA%\lazymkv";
/// The file of `DATA_FILES` that has the settings.
const SETTINGS: &str = "settings.json";
/// The settings that name a folder of the user's.
const CHOSEN: [&str; 4] = ["staging_root", "movies_root", "tv_root", "tuning_root"];

/// Takes lazymkv's things away: what agent mode set up and the app's folder, and with `all` also the logs of agent
/// mode, the passwords and the data folder. No failure stops it. Gives a line for each thing that is left.
pub(crate) fn undo(pc: &dyn SetupPc, all: bool) -> Vec<String> {
    if let Err(reason) = nothing_runs(pc) {
        return vec![format!("{reason}, so nothing was deleted.")];
    }
    let mut left = Vec::new();
    let user = pc.user_folder().filter(|folder| folder.is_absolute());
    let shown = user.as_deref().unwrap_or(Path::new(USER_FOLDER));
    if let Some((code, reason)) = menu_remove(pc, &["menu-remove"], user.as_deref(), &[WORK_DIR, RUNS_DIR]) {
        let place = match code {
            // The work folder is gone by then.
            Some(LOCK_LEFT) => Some(shown.with_file_name(USER_LOCK)),
            // The first three come before `menu-remove` has a work folder. At the last one it has taken away again what
            // it made itself.
            Some(NO_LAUNCHER | LAUNCHER_CHANGEABLE | NO_WORK_FOLDER | NOT_TAKEN_DOWN) => {
                Some(shown.join(WORK_DIR)).filter(|work| !is_gone(work))
            }
            _ => Some(shown.join(WORK_DIR)),
        };
        let place = place.map(|place| format!(" You find it in {}.", place.display())).unwrap_or_default();
        left.push(format!("What agent mode set up is still there: {reason}.{place}"));
    }
    if all {
        if let Some((_, reason)) = menu_remove(pc, &["menu-remove", "--runs"], user.as_deref(), &[RUNS_DIR]) {
            let place = shown.join(RUNS_DIR).display().to_string();
            left.push(format!("The logs of agent mode are still there: {reason}. You find them in {place}."));
        }
        if let Err(reason) = forget(pc) {
            left.push(format!(
                "The stored passwords are still there ({reason}). You find them in Windows' Credential Manager. Their \
                 names begin with {CREDENTIAL_PREFIX}"
            ));
        }
    }
    left.extend(app_folder(pc));
    if all {
        left.extend(data_folder(pc));
    }
    left
}

/// Whether neither the engine nor the app runs. Err says why not.
fn nothing_runs(pc: &dyn SetupPc) -> Result<(), String> {
    match pc.running() {
        Ok(running) if running == Running::default() => Ok(()),
        Ok(_) => Err("lazymkv still runs".to_string()),
        Err(detail) => Err(format!("Windows did not say which programs run: {detail}")),
    }
}

/// Runs this program with `args`, which is a `menu-remove`, as the user. When it did not do it, gives its exit code, if
/// it gave one, and the reason. When it could not even start and none of the folders `made` is below `user`, there is
/// nothing to remove and so nothing to say (TS-R26).
fn menu_remove(pc: &dyn SetupPc, args: &[&str], user: Option<&Path>, made: &[&str]) -> Option<(Option<i32>, String)> {
    match pc.own_program().and_then(|program| pc.as_user(&program, args, MOST)) {
        Ok(Some(0)) => None,
        Ok(Some(code)) => Some((Some(code), why(code))),
        Ok(None) => Some((None, "it did not end".to_string())),
        Err(reason) => {
            let used = user.is_none_or(|user| made.iter().any(|name| !is_gone(&user.join(name))));
            used.then_some((None, reason))
        }
    }
}

/// Deletes the passwords that this program sees, and with Administrator protection the user's own too, which only a
/// program that runs as the user sees (AP-R9). Both are tried. Err is the first reason why some are still there.
fn forget(pc: &dyn SetupPc) -> Result<(), String> {
    let own = pc.forget_passwords();
    let users = forget_as_user(pc);
    own.and(users)
}

/// Starts `setup forget` as the user, when the user is not the account that this program runs as.
fn forget_as_user(pc: &dyn SetupPc) -> Result<(), String> {
    if pc.own_sid()? == pc.user_sid()? {
        return Ok(());
    }
    match pc.as_user(&pc.own_program()?, &["setup", "forget"], MOST)? {
        Some(0) => Ok(()),
        Some(_) => Err("the program that deletes them did not do it".to_string()),
        None => Err("it did not end".to_string()),
    }
}

/// Deletes the desktop app's files and its folder. Gives the line when something of it is left. Nothing is deleted here
/// or in `data_folder` but in a folder that is held (TS-E14): an ordinary program can make one that is not there at any
/// moment, also as a link to another folder.
fn app_folder(pc: &dyn SetupPc) -> Option<String> {
    let what = "The desktop app's own files are still there";
    let Some(folder) = whole(pc.app_folder()) else { return Some(format!("{what}: Windows did not say where.")) };
    let held = pc.hold_app_folder(&folder).transpose()?;
    // Somebody can have started lazymkv while `menu-remove` ran.
    let deleted = nothing_runs(pc).and(held).and_then(|held| delete(held, &folder, &[], &APP_FILES, None));
    deleted.err().map(|reason| format!("{what}: {reason}. You find them in {}.", folder.display()))
}

/// Deletes the data folder but for the folders that the user chose. While one of those stays the settings stay too, so
/// that the next removal, also one after a new installation, still knows it. Gives a line for each of those folders,
/// and one when something else is left.
fn data_folder(pc: &dyn SetupPc) -> Vec<String> {
    let what = "Your settings and lazymkv's list of discs are still there";
    let Some(folder) = whole(pc.data_folder()) else { return vec![format!("{what}: Windows did not say where.")] };
    let mut left = Vec::new();
    let Some(held) = pc.hold_folder(&folder).transpose() else { return left };
    let deleted = held.and_then(|held| {
        let (goes, stays) = by_choice(&folder)?;
        // Once more, since the places of the user's folders can have taken a while.
        nothing_runs(pc)?;
        pc.look_at_folder(&folder)?;
        left.extend(stays.iter().map(|chosen| {
            format!(
                "The folder {chosen} is still there, because you chose it for your movies, shows or rips. lazymkv's \
                 settings stay with it, since they name it."
            )
        }));
        let kept = if stays.is_empty() { None } else { Some(SETTINGS) };
        delete(held, &folder, &goes, &DATA_FILES, kept)
    });
    if let Err(reason) = deleted {
        left.push(format!("{what}: {reason}. You find them in {}.", folder.display()));
    }
    left
}

/// The folder that Windows named. None for one without a whole path, which would be below the folder that this program
/// was started in.
fn whole(folder: Option<PathBuf>) -> Option<PathBuf> {
    folder.filter(|folder| folder.is_absolute())
}

/// Whether nothing is at `path`. What can't be read counts as there.
fn is_gone(path: &Path) -> bool {
    fs::symlink_metadata(path).is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
}

/// Deletes `folders` with all that is in them and `files` with their half-written copies, by these names and nothing
/// else in `folder`, which is `held`, and then `folder` itself when it is empty. The file `kept` stays, its
/// half-written copy does not. The folders go first, so that a removal that was cut short still finds the settings the
/// next time, which say what the user chose. Err names what was not deleted.
fn delete(
    held: HeldFolder,
    folder: &Path,
    folders: &[&str],
    files: &[&str],
    kept: Option<&str>,
) -> Result<(), String> {
    let mut left = Vec::new();
    let mut note = |name: &str, deleted: io::Result<()>| {
        let failed = deleted.err().filter(|error| !is_absent(error));
        left.extend(failed.map(|error| format!("{name} ({error})")));
    };
    for name in folders {
        note(name, fs::remove_dir_all(folder.join(name)));
    }
    let files = files.iter().flat_map(|name| [name.to_string(), format!("{name}{TEMP_SUFFIX}")]);
    for name in files.filter(|name| Some(name.as_str()) != kept) {
        note(&name, fs::remove_file(folder.join(&name)));
    }
    // Windows deletes no folder that is held. From here on only the folder itself goes by its path, and a link in its
    // place would go itself, not what it leads to.
    drop(held);
    // It fails when somebody else has something in there, which is no news.
    let _ = fs::remove_dir(folder);
    if left.is_empty() {
        Ok(())
    } else {
        Err(format!("Windows did not delete {}", left.join(", ")))
    }
}

/// Of the lazymkv folders in the data folder `data`, the names of those that go, and the paths of the folders that the
/// user chose in the others, as the user wrote them, each once. Err says why that is not known. A folder that the user
/// chose once and has changed in the settings since, or gave as a share of this same PC, is not recognised.
fn by_choice(data: &Path) -> Result<(Vec<&'static str>, Vec<String>), String> {
    let chosen = chosen(data).ok_or_else(|| "lazymkv could not read which folders you chose".to_string())?;
    let (mut goes, mut stays) = (Vec::new(), Vec::<String>::new());
    for name in DATA_FOLDERS {
        let folder = data.join(name);
        if is_gone(&folder) {
            continue;
        }
        let mut chosen_in_it = false;
        for root in &chosen {
            if !holds(&folder, root)? {
                continue;
            }
            chosen_in_it = true;
            // The user can have written the same folder in two ways.
            if !stays.iter().any(|other| within(root, Path::new(other)) && within(other, Path::new(root))) {
                stays.push(root.clone());
            }
        }
        if !chosen_in_it {
            goes.push(name);
        }
    }
    Ok((goes, stays))
}

/// The folders that the user chose, as the settings in `data` have them. Without a settings file nothing was chosen.
/// None when the file does not say it: when it can't be read, or a folder in it is no whole path. To Windows a path
/// without a drive is none, since it begins on the drive that the program runs on.
fn chosen(data: &Path) -> Option<Vec<String>> {
    let settings = match fs::read_to_string(data.join(SETTINGS)) {
        Ok(text) => serde_json::from_str::<Map<String, Value>>(&text).ok()?,
        Err(error) if is_absent(&error) => Map::new(),
        Err(_) => return None,
    };
    let mut chosen = Vec::new();
    for key in CHOSEN {
        let root = match settings.get(key) {
            None | Some(Value::Null) => continue,
            Some(value) => value.as_str()?,
        };
        if configured_root(Some(root)).is_none() {
            continue;
        }
        if !is_absolute_root(root) || (cfg!(windows) && !Path::new(root).is_absolute()) {
            return None;
        }
        chosen.push(root.to_string());
    }
    Some(chosen)
}

/// Whether the folder `root`, which the user chose, is there and is lazymkv's folder `own` or in it: by the names, and
/// else by the places that both lead to. A share goes by its name alone, as in the engine's check of a new folder, so
/// that nobody waits for a computer that is off. Err when Windows does not say where a path leads.
fn holds(own: &Path, root: &str) -> Result<bool, String> {
    if within(root, own) {
        return Ok(!is_gone(Path::new(root)));
    }
    if host_of(root).is_some() {
        return Ok(false);
    }
    let not_said = |path: &Path| format!("Windows does not say where {} leads", path.display());
    match fs::canonicalize(root) {
        Ok(place) => {
            let own = fs::canonicalize(own).map_err(|_| not_said(own))?;
            Ok(within(place.to_str().ok_or_else(|| not_said(&place))?, &own))
        }
        // What is not there is in no folder.
        Err(error) if is_absent(&error) => Ok(false),
        Err(_) => Err(not_said(Path::new(root))),
    }
}

/// Whether `root` is `own` or in it, by the names alone.
fn within(root: &str, own: &Path) -> bool {
    matches!(own_folder(root, &[own.display().to_string()]), Some(OwnFolder::Inside(_)))
}

fn is_absent(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::NotFound
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeSet;

    use lazymkv_core::settings::Settings;
    use lazymkv_core::testsupport::Scratch;
    use lazymkv_platform::fakes::FakePc;
    use serde_json::json;

    use super::super::tests::{APP, ENGINE};
    use super::*;
    use crate::menu_remove::{RUNS_LEFT, WORK_FOLDER_LEFT};

    /// How the line for the data folder begins.
    const DATA_LEFT: &str = "Your settings and lazymkv's list of discs are still there: ";

    thread_local! {
        /// The folders of the PCs, which go when the test's thread ends.
        static FOLDERS: RefCell<Vec<Scratch>> = const { RefCell::new(Vec::new()) };
    }

    /// A PC in a folder of its own, on which none of lazymkv's folders is.
    fn never_used() -> FakePc {
        let scratch = Scratch::new("ctl-setup-undo");
        let pc = FakePc::fresh(&scratch.0);
        FOLDERS.with_borrow_mut(|folders| folders.push(scratch));
        pc
    }

    /// A PC on which lazymkv and its agent mode were used: everything of the lists is there, with a file in each
    /// folder, and in both folders also `mine.txt`, which somebody else put there.
    fn installed() -> FakePc {
        let pc = never_used();
        let (data, app, user) = (data(&pc), app(&pc), pc.user_folder.clone().unwrap());
        let agent = [user.join(WORK_DIR), user.join(RUNS_DIR)];
        for folder in DATA_FOLDERS.map(|name| data.join(name)).into_iter().chain(agent) {
            fs::create_dir_all(folder.join("a")).unwrap();
            fs::write(folder.join("a").join("file.txt"), "").unwrap();
        }
        fs::create_dir_all(&app).unwrap();
        for file in DATA_FILES.map(|name| data.join(name)).into_iter().chain(APP_FILES.map(|name| app.join(name))) {
            fs::write(file, "{}").unwrap();
        }
        for folder in [data, app] {
            fs::write(folder.join("mine.txt"), "").unwrap();
        }
        pc
    }

    /// `installed` with the text `settings` in `settings.json`.
    fn with_settings(settings: impl AsRef<[u8]>) -> FakePc {
        let pc = installed();
        fs::write(data(&pc).join("settings.json"), settings).unwrap();
        pc
    }

    fn data(pc: &FakePc) -> PathBuf {
        pc.data_folder.clone().unwrap()
    }

    fn app(pc: &FakePc) -> PathBuf {
        pc.app_folder.clone().unwrap()
    }

    /// The names in `folder`, sorted.
    fn names(folder: &Path) -> Vec<String> {
        let entries = fs::read_dir(folder).unwrap();
        let mut names: Vec<_> = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    /// The line for a folder that the user chose.
    fn chosen(folder: &str) -> String {
        format!(
            "The folder {folder} is still there, because you chose it for your movies, shows or rips. lazymkv's \
             settings stay with it, since they name it."
        )
    }

    /// A link at `at` to the folder `target`: on Windows a junction, which needs no right.
    fn link(target: &Path, at: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, at).unwrap();
        #[cfg(windows)]
        {
            let mut mklink = std::process::Command::new("cmd");
            let made = mklink.arg("/c").arg("mklink").arg("/J").arg(at).arg(target).output().unwrap();
            assert!(made.status.success(), "mklink /J failed");
        }
    }

    /// Takes the link at `at` away, and nothing of what it leads to.
    fn unlink(at: &Path) {
        let gone = if cfg!(windows) { fs::remove_dir(at) } else { fs::remove_file(at) };
        gone.unwrap();
    }

    #[test]
    fn without_all_only_agent_mode_and_the_apps_files_go() {
        let pc = installed();
        assert_eq!(undo(&pc, false), [""; 0]);
        assert_eq!(pc.started(), [["menu-remove"]]);
        assert_eq!(names(&app(&pc)), ["mine.txt"]);
        assert_eq!(names(&data(&pc)).len(), DATA_FILES.len() + DATA_FOLDERS.len() + 1);
        assert!(!pc.passwords_forgotten());
    }

    #[test]
    fn with_all_everything_of_lazymkv_goes_and_nothing_else() {
        let pc = installed();
        fs::write(data(&pc).join("jobs/a/more.txt"), "").unwrap();
        fs::write(data(&pc).join("settings.json.lazymkv-tmp"), "").unwrap();
        fs::write(data(&pc).join("mine.txt.lazymkv-tmp"), "").unwrap();
        assert_eq!(undo(&pc, true), [""; 0]);
        assert_eq!(pc.started(), [vec!["menu-remove"], vec!["menu-remove", "--runs"]]);
        assert_eq!(names(&data(&pc)), ["mine.txt", "mine.txt.lazymkv-tmp"]);
        assert_eq!(names(&app(&pc)), ["mine.txt"]);
        assert!(pc.passwords_forgotten());
        // This program has raised rights, so it leaves the user's own folder to `menu-remove`, here a stand-in.
        assert_eq!(names(&pc.user_folder.clone().unwrap()), [RUNS_DIR, WORK_DIR]);
    }

    #[test]
    fn a_folder_that_is_empty_then_goes_too() {
        let pc = installed();
        for folder in [data(&pc), app(&pc)] {
            fs::remove_file(folder.join("mine.txt")).unwrap();
        }
        assert_eq!(undo(&pc, true), [""; 0]);
        assert!(!data(&pc).exists() && !app(&pc).exists());
        assert!(data(&pc).parent().unwrap().exists());
    }

    #[test]
    fn folders_that_are_not_there_are_fine() {
        let pc = never_used();
        assert_eq!(undo(&pc, true), [""; 0]);
        assert_eq!(undo(&pc, false), [""; 0]);
    }

    /// An ordinary program can make a folder in `C:\ProgramData` that is not there, also as a link to another one, and
    /// take it away again, at any moment.
    #[test]
    fn nothing_is_deleted_behind_a_link_that_comes_and_goes() {
        for moments in 0..8 {
            // Whether the links are there at first, at the moment at which a folder is held, and after it.
            let [first, held, after] = [1, 2, 4].map(|moment| moments & moment != 0);
            for all in [false, true] {
                let pc = never_used();
                let theirs = app(&pc).with_file_name("theirs");
                fs::create_dir_all(theirs.join("jobs")).unwrap();
                for name in ["app.log", "settings.json"] {
                    fs::write(theirs.join(name), "{}").unwrap();
                }
                let (target, places) = (theirs.clone(), [app(&pc), data(&pc)]);
                let set = move |there: bool| {
                    for place in &places {
                        match (is_gone(place), there) {
                            (true, true) => link(&target, place),
                            (false, false) => unlink(place),
                            _ => {}
                        }
                    }
                };
                set(first);
                let around_hold = Box::new(move |before| set(if before { held } else { after }));
                let left = undo(&FakePc { around_hold: Some(around_hold), ..pc }, all);
                let case = format!("{first} {held} {after}, --all: {all}: {left:?}");
                assert_eq!(names(&theirs), ["app.log", "jobs", "settings.json"], "{case}");
                // Only what is there at that moment is refused and named.
                assert_eq!(left.len(), if held { 1 + usize::from(all) } else { 0 }, "{case}");
            }
        }
    }

    /// The look at the folder refuses one with a link in it, so this is about a link that comes after that.
    #[test]
    fn a_link_in_a_folder_of_the_list_goes_and_what_it_leads_to_stays() {
        let pc = installed();
        let films = data(&pc).with_file_name("films");
        fs::create_dir(&films).unwrap();
        fs::write(films.join("film.mkv"), "a film").unwrap();
        let out = data(&pc).join("jobs").join("a").join("out");
        link(&films, &out);
        assert!(out.join("film.mkv").exists(), "proves nothing: the link leads elsewhere");
        assert_eq!(undo(&pc, true), [""; 0]);
        assert_eq!(names(&data(&pc)), ["mine.txt"]);
        assert_eq!(fs::read_to_string(films.join("film.mkv")).unwrap(), "a film");
    }

    #[test]
    fn what_is_left_is_named_with_its_place_and_the_rest_goes_on() {
        let pc = FakePc {
            user_codes: vec![Ok(Some(WORK_FOLDER_LEFT)), Ok(Some(RUNS_LEFT))],
            passwords: Err("Windows' error 1312".into()),
            ..installed()
        };
        let user = pc.user_folder.clone().unwrap();
        assert_eq!(undo(&pc, true), [
            format!(
                "What agent mode set up is still there: its work folder could not be deleted. You find it in {}.",
                user.join("menu-work").display()
            ),
            format!(
                "The logs of agent mode are still there: a folder in it could not be deleted. You find them in {}.",
                user.join("menu-agent").display()
            ),
            "The stored passwords are still there (Windows' error 1312). You find them in Windows' Credential Manager. \
             Their names begin with lazymkv:"
                .to_string(),
        ]);
        assert_eq!(names(&data(&pc)), ["mine.txt"]);
        assert_eq!(names(&app(&pc)), ["mine.txt"]);
    }

    /// `menu-remove` deletes the work folder before the lock file, so only that is there to be named.
    #[test]
    fn a_lock_file_that_is_left_is_named_itself() {
        let pc = FakePc { user_codes: vec![Ok(Some(LOCK_LEFT))], ..never_used() };
        let lock = pc.user_folder.clone().unwrap().with_file_name("lazymkv-menu-launch.lock");
        let begin = "What agent mode set up is still there: its lock file could not be deleted. You find it in";
        assert_eq!(undo(&pc, false), [format!("{begin} {}.", lock.display())]);
    }

    /// The container itself is in no folder.
    #[test]
    fn a_container_that_is_left_has_a_place_only_while_the_work_folder_is_there() {
        let left = |pc: FakePc, code| undo(&FakePc { user_codes: vec![Ok(Some(code))], ..pc }, false);
        // The first three come before `menu-remove` has a work folder.
        for code in [NO_LAUNCHER, LAUNCHER_CHANGEABLE, NO_WORK_FOLDER, NOT_TAKEN_DOWN] {
            let line = format!("What agent mode set up is still there: {}.", why(code));
            assert_eq!(left(never_used(), code), [line.as_str()]);
            let pc = installed();
            let place = pc.user_folder.clone().unwrap().join("menu-work");
            assert_eq!(left(pc, code), [format!("{line} You find it in {}.", place.display())]);
        }
    }

    /// Where a file of the list should be there is a folder with something in it. It is not lazymkv's.
    #[test]
    fn what_windows_does_not_delete_is_named_and_the_rest_goes_on() {
        let pc = installed();
        for file in [data(&pc).join("drives.json"), app(&pc).join("app-zoom")] {
            fs::remove_file(&file).unwrap();
            fs::create_dir(&file).unwrap();
            fs::write(file.join("film.mkv"), "").unwrap();
        }
        let left = undo(&pc, true);
        assert_eq!(left.len(), 2, "{left:?}");
        let begins = [
            "The desktop app's own files are still there: Windows did not delete app-zoom (".to_string(),
            format!("{DATA_LEFT}Windows did not delete drives.json ("),
        ];
        for ((line, begin), folder) in left.iter().zip(begins).zip([app(&pc), data(&pc)]) {
            assert!(line.starts_with(&begin), "{line}");
            assert!(line.ends_with(&format!("). You find them in {}.", folder.display())), "{line}");
        }
        assert_eq!(names(&app(&pc)), ["app-zoom", "mine.txt"]);
        assert_eq!(names(&data(&pc)), ["drives.json", "mine.txt"]);
        assert!(data(&pc).join("drives.json/film.mkv").exists());
    }

    #[test]
    fn a_program_that_does_not_end_is_given_two_minutes() {
        let pc = FakePc { user_codes: vec![Ok(None)], ..installed() };
        let place = pc.user_folder.clone().unwrap().join("menu-work");
        let begin = "What agent mode set up is still there: it did not end. You find it in";
        assert_eq!(undo(&pc, true), [format!("{begin} {}.", place.display())]);
        assert_eq!(pc.now(), Duration::from_secs(120));
        assert_eq!(pc.started().len(), 2, "the logs are tried all the same (TS-R25)");
    }

    /// TS-R26.
    #[test]
    fn without_a_desktop_agent_mode_is_named_only_if_it_was_used() {
        let no_desktop = |pc: FakePc| {
            let error = || Err("no desktop of the user was found".to_string());
            FakePc { user_codes: vec![error(), error()], ..pc }
        };
        assert_eq!(undo(&no_desktop(never_used()), false), [""; 0]);
        assert_eq!(undo(&no_desktop(never_used()), true), [""; 0]);
        assert_eq!(undo(&no_desktop(installed()), false).len(), 1);
        let left = undo(&no_desktop(installed()), true);
        assert_eq!(left.len(), 2, "{left:?}");
        assert!(left[0].starts_with("What agent mode set up is still there: no desktop of the user was found. "));
        // With one of the two folders only.
        let pc = no_desktop(installed());
        fs::remove_dir_all(pc.user_folder.clone().unwrap().join(RUNS_DIR)).unwrap();
        assert_eq!(undo(&pc, true).len(), 1, "there are no logs");
        let pc = no_desktop(installed());
        fs::remove_dir_all(pc.user_folder.clone().unwrap().join(WORK_DIR)).unwrap();
        assert_eq!(undo(&pc, true).len(), 2, "a run made the logs, so agent mode was used");
        // Nobody can look where the folder is not known.
        let place = PathBuf::from(r"%LOCALAPPDATA%\lazymkv").join("menu-work");
        let left = undo(&FakePc { user_folder: None, ..no_desktop(never_used()) }, false);
        assert_eq!(left.len(), 1);
        assert!(left[0].ends_with(&format!(" You find it in {}.", place.display())), "{}", left[0]);
    }

    /// TS-R28.
    #[test]
    fn a_folder_with_a_link_in_it_and_a_running_engine_are_left_alone() {
        let link = || Err("D is a link or a junction; the engine will not use the data folder D".to_string());
        let pc = FakePc { data_look: link(), ..installed() };
        let left = undo(&pc, true);
        assert_eq!(left.len(), 1);
        assert!(left[0].starts_with(&format!("{DATA_LEFT}D is a link or a junction; ")), "{}", left[0]);
        assert!(left[0].ends_with(&format!(" You find them in {}.", data(&pc).display())), "{}", left[0]);
        assert_eq!(names(&data(&pc)), names(&data(&installed())));
        assert_eq!(names(&app(&pc)), ["mine.txt"]);
        let pc = FakePc { app_look: link(), ..installed() };
        let left = undo(&pc, true);
        assert_eq!(left.len(), 1);
        assert!(left[0].starts_with("The desktop app's own files are still there: D is a link"), "{}", left[0]);
        assert_eq!(names(&app(&pc)).len(), APP_FILES.len() + 1);
        assert_eq!(names(&data(&pc)), ["mine.txt"]);
        for running in [ENGINE, APP] {
            let pc = installed().until(Duration::ZERO, running);
            assert_eq!(undo(&pc, true), ["lazymkv still runs, so nothing was deleted."]);
            untouched(&pc);
        }
        let pc = FakePc { no_list: Some("its list is empty".into()), ..installed() };
        let line = "Windows did not say which programs run: its list is empty, so nothing was deleted.";
        assert_eq!(undo(&pc, true), [line]);
        untouched(&pc);
    }

    /// Nothing at all was done on `pc`, which was `installed`.
    fn untouched(pc: &FakePc) {
        assert!(pc.started().is_empty() && !pc.passwords_forgotten());
        assert_eq!(names(&data(pc)).len(), DATA_FILES.len() + DATA_FOLDERS.len() + 1);
        assert_eq!(names(&app(pc)).len(), APP_FILES.len() + 1);
    }

    /// AP-R9.
    #[test]
    fn with_the_protection_the_users_own_passwords_go_too() {
        let forget = vec!["setup".to_string(), "forget".to_string()];
        let pc = installed().protected();
        assert_eq!(undo(&pc, true), Vec::<String>::new());
        assert!(pc.passwords_forgotten() && pc.started().contains(&forget));
        // Without it, and without "all", nobody is asked to.
        for (pc, all) in [(installed(), true), (installed().protected(), false)] {
            undo(&pc, all);
            assert!(!pc.started().contains(&forget));
        }
    }

    /// Review Focus 4. The first two starts are `menu-remove`'s.
    #[test]
    fn passwords_that_stay_with_the_user_are_named() {
        let gone = || Ok(Some(0));
        for (answer, reason) in [
            (Err("no desktop of the user was found".to_string()), "no desktop of the user was found"),
            (Ok(Some(1)), "the program that deletes them did not do it"),
            (Ok(None), "it did not end"),
        ] {
            let pc = FakePc { user_codes: vec![gone(), gone(), answer], ..installed() }.protected();
            let line = format!(
                "The stored passwords are still there ({reason}). You find them in Windows' Credential Manager. Their \
                 names begin with lazymkv:"
            );
            assert_eq!(undo(&pc, true), [line]);
            assert!(!data(&pc).join("settings.json").exists(), "the rest goes on");
        }
    }

    /// A failure of the own store does not keep the user's passwords (AP-R9).
    #[test]
    fn the_users_passwords_go_even_when_the_own_store_fails() {
        let gone = || Ok(Some(0));
        let user_codes = vec![gone(), gone(), Ok(Some(1))];
        let pc = FakePc { user_codes, passwords: Err("Windows' error 5".into()), ..installed() }.protected();
        let line = "The stored passwords are still there (Windows' error 5). You find them in Windows' Credential \
                    Manager. Their names begin with lazymkv:";
        assert_eq!(undo(&pc, true), [line]);
        assert!(pc.started().contains(&vec!["setup".to_string(), "forget".to_string()]));
    }

    /// `menu-remove` can take minutes, and lazymkv's icons are still there.
    #[test]
    fn lazymkv_that_is_started_meanwhile_keeps_its_folders() {
        let pc = FakePc { user_codes: vec![Ok(None)], ..installed() }.until(Duration::from_secs(60), ENGINE);
        let left = undo(&pc, true);
        let begin = "The desktop app's own files are still there";
        let expected = [
            format!("{begin}: lazymkv still runs. You find them in {}.", app(&pc).display()),
            format!("{DATA_LEFT}lazymkv still runs. You find them in {}.", data(&pc).display()),
        ];
        assert_eq!(left[1..], expected);
        assert_eq!(names(&data(&pc)).len(), DATA_FILES.len() + DATA_FOLDERS.len() + 1);
        assert_eq!(names(&app(&pc)).len(), APP_FILES.len() + 1);
    }

    /// Reading the settings and asking for the places of the user's folders can take a while.
    #[test]
    fn the_data_folder_is_looked_at_again_right_before_the_deletion() {
        let pc = FakePc { later_look: Some(Err("D is a link".into())), ..with_settings("{}") };
        let line = format!("{DATA_LEFT}D is a link. You find them in {}.", data(&pc).display());
        assert_eq!(undo(&pc, true), [line]);
        assert_eq!(names(&data(&pc)).len(), DATA_FILES.len() + DATA_FOLDERS.len() + 1);
    }

    /// An empty or a relative path would be a folder below the one that this program was started in.
    #[test]
    fn a_folder_that_windows_does_not_name_whole_is_not_touched() {
        for path in [None, Some(PathBuf::new()), Some("lazymkv".into())] {
            let pc = FakePc { data_folder: path.clone(), app_folder: path.clone(), ..installed() };
            let left = undo(&pc, true);
            let expected = [
                "The desktop app's own files are still there: Windows did not say where.".to_string(),
                format!("{DATA_LEFT}Windows did not say where."),
            ];
            assert_eq!(left, expected, "{path:?}");
        }
    }

    /// "Never touched, whatever the answer: the movie, TV, staging and tuning folders."
    #[test]
    fn a_folder_that_the_user_chose_stays_with_all_that_is_in_it() {
        for key in ["staging_root", "movies_root", "tv_root", "tuning_root"] {
            for below in ["work", "work/a", "work/a/films"] {
                let pc = installed();
                let root = data(&pc).join(below);
                fs::create_dir_all(&root).unwrap();
                fs::write(root.join("film.mkv"), "").unwrap();
                let root = root.display().to_string();
                fs::write(data(&pc).join("settings.json"), json!({ key: root }).to_string()).unwrap();
                assert_eq!(undo(&pc, true), [chosen(&root)], "{key} {below}");
                assert_eq!(names(&data(&pc)), ["mine.txt", "settings.json", "work"], "{key} {below}");
                assert!(Path::new(&root).join("film.mkv").exists() && data(&pc).join("work/a/file.txt").exists());
                assert_eq!(names(&app(&pc)), ["mine.txt"]);
                assert!(pc.passwords_forgotten());
            }
        }
    }

    /// A new setting with a folder of the user's belongs into `CHOSEN`.
    #[test]
    fn every_folder_of_the_settings_is_asked_about() {
        let settings = serde_json::to_value(Settings::default()).unwrap();
        let names = settings.as_object().unwrap().keys().filter(|name| name.ends_with("_root"));
        assert_eq!(names.cloned().collect::<BTreeSet<_>>(), CHOSEN.map(String::from).into());
    }

    #[test]
    fn each_folder_that_the_user_chose_has_its_line() {
        let pc = installed();
        let below = |path: &str| data(&pc).join(path).display().to_string();
        let settings = json!({"staging_root": below("work/rips"), "movies_root": below("work/films"),
            "tv_root": below("jobs"), "tuning_root": below("work/films")});
        fs::write(data(&pc).join("settings.json"), settings.to_string()).unwrap();
        for folder in ["work/rips", "work/films"] {
            fs::create_dir(below(folder)).unwrap();
        }
        let expected = [chosen(&below("jobs")), chosen(&below("work/rips")), chosen(&below("work/films"))];
        assert_eq!(undo(&pc, true), expected);
        assert_eq!(names(&data(&pc)), ["jobs", "mine.txt", "settings.json", "work"]);
        // One that is not there any more keeps nothing, and the others stay.
        fs::remove_dir(below("work/rips")).unwrap();
        assert_eq!(undo(&pc, true), [chosen(&below("jobs")), chosen(&below("work/films"))]);
        fs::remove_dir(below("work/films")).unwrap();
        assert_eq!(undo(&pc, true), [chosen(&below("jobs"))]);
        assert_eq!(names(&data(&pc)), ["jobs", "mine.txt", "settings.json"]);
        // Without `--all` nothing of the data folder is asked about.
        assert_eq!(undo(&with_settings(settings.to_string()), false), [""; 0]);
    }

    #[test]
    fn a_folder_that_is_written_in_two_ways_has_one_line() {
        let pc = installed();
        let films = data(&pc).join("work").join("films");
        fs::create_dir(&films).unwrap();
        let films = films.display().to_string();
        let ways = [films.clone(), format!("{films}/"), format!("{films}/../films"), films.clone()];
        let settings: Map<String, Value> = CHOSEN.map(String::from).into_iter().zip(ways.map(Value::from)).collect();
        fs::write(data(&pc).join("settings.json"), Value::from(settings).to_string()).unwrap();
        assert_eq!(undo(&pc, true), [chosen(&films)]);
        assert_eq!(names(&data(&pc)), ["mine.txt", "settings.json", "work"]);
    }

    /// The settings are the only thing that names the folder, so they stay for as long as it does.
    #[test]
    fn a_chosen_folder_is_still_known_the_next_time() {
        for below in ["work", "work/a/rips"] {
            let pc = installed();
            let root = data(&pc).join(below);
            fs::create_dir_all(&root).unwrap();
            fs::write(root.join("film.mkv"), "a film").unwrap();
            let settings = json!({ "staging_root": root.display().to_string(), "cleanup": 7 }).to_string();
            fs::write(data(&pc).join("settings.json"), &settings).unwrap();
            for time in ["first", "second", "third"] {
                // As after a new installation, which brings the other files again.
                for name in ["engine.log", "settings.json.lazymkv-tmp"] {
                    fs::write(data(&pc).join(name), "").unwrap();
                }
                assert_eq!(undo(&pc, true), [chosen(&root.display().to_string())], "{below}, {time} time");
                assert_eq!(names(&data(&pc)), ["mine.txt", "settings.json", "work"], "{below}, {time} time");
                assert_eq!(fs::read_to_string(data(&pc).join("settings.json")).unwrap(), settings);
                assert_eq!(fs::read_to_string(root.join("film.mkv")).unwrap(), "a film");
            }
            // The user moves it away.
            let away = data(&pc).with_file_name("films");
            fs::rename(&root, &away).unwrap();
            assert_eq!(undo(&pc, true), [""; 0], "{below}");
            assert_eq!(names(&data(&pc)), ["mine.txt"], "{below}");
            assert_eq!(fs::read_to_string(away.join("film.mkv")).unwrap(), "a film");
        }
    }

    /// The user can have written the path of `work/films` in any of these ways. The ones "for Windows" lead there on
    /// Windows only, so elsewhere only the comparison of the names is tried with them.
    #[test]
    fn a_chosen_folder_is_known_however_its_path_is_written() {
        type Written = fn(&Path) -> String;
        let ways: [(&str, Written); 8] = [
            ("letters, for Windows", |work| work.join("films").display().to_string().to_ascii_uppercase()),
            ("a slash at the end", |work| format!("{}/", work.join("films").display())),
            ("a backslash at the end, for Windows", |work| format!(r"{}\", work.join("films").display())),
            ("a slash", |work| format!("{}/films", work.display())),
            ("a backslash, for Windows", |work| format!(r"{}\films", work.display())),
            ("a way back", |work| format!("{}/films/../films", work.display())),
            // On Windows CI the temporary folder has a short name, and on a Mac it is behind a link.
            ("its real place", |work| fs::canonicalize(work.join("films")).unwrap().display().to_string()),
            ("a link", |work| {
                let outside = work.ancestors().nth(3).unwrap().join("outside");
                link(&work.join("a"), &outside);
                outside.join("films").display().to_string()
            }),
        ];
        for (way, written) in ways {
            let pc = installed();
            let work = data(&pc).join("work");
            fs::create_dir_all(work.join("films")).unwrap();
            fs::create_dir_all(work.join("a/films")).unwrap();
            let root = written(&work);
            if way.ends_with("for Windows") && !cfg!(windows) {
                assert!(within(&root, &work), "{way}");
                continue;
            }
            fs::write(data(&pc).join("settings.json"), json!({"movies_root": root}).to_string()).unwrap();
            assert_eq!(undo(&pc, true), [chosen(&root)], "{way}");
            assert_eq!(names(&data(&pc)), ["mine.txt", "settings.json", "work"], "{way}");
            assert_eq!(names(&work), ["a", "films"], "{way}");
        }
    }

    #[test]
    fn what_the_user_chose_elsewhere_keeps_nothing_here() {
        let outside = never_used();
        let elsewhere = data(&outside);
        fs::create_dir_all(elsewhere.join("work")).unwrap();
        for root in [
            elsewhere.join("work").display().to_string(),
            elsewhere.join("not-there").display().to_string(),
            r"\\nas.example\media\Movies".to_string(),
            "//nas.example/media/work".to_string(),
        ] {
            let pc = with_settings(json!({"movies_root": root}).to_string());
            assert_eq!(undo(&pc, true), [""; 0], "{root}");
            assert_eq!(names(&data(&pc)), ["mine.txt"], "{root}");
        }
        // A name that only begins like one of the list, and a folder around lazymkv's: the list goes, and what is not
        // on it stays.
        for below in ["work-films", "."] {
            let pc = installed();
            let root = data(&pc).join(below);
            fs::create_dir_all(root.join("Film (2001)")).unwrap();
            let settings = json!({ "movies_root": root.display().to_string() });
            fs::write(data(&pc).join("settings.json"), settings.to_string()).unwrap();
            assert_eq!(undo(&pc, true), [""; 0], "{below}");
            assert!(root.join("Film (2001)").exists() && !data(&pc).join("work").exists(), "{below}");
        }
        // One in a folder of the list that is not there, of which a line would be wrong.
        let pc = installed();
        let settings = json!({ "staging_root": data(&pc).join("work/rips").display().to_string() });
        fs::write(data(&pc).join("settings.json"), settings.to_string()).unwrap();
        fs::remove_dir_all(data(&pc).join("work")).unwrap();
        assert_eq!(undo(&pc, true), [""; 0]);
        assert_eq!(names(&data(&pc)), ["mine.txt"]);
    }

    #[test]
    fn settings_without_a_chosen_folder_keep_nothing() {
        let none = json!({"staging_root": null, "movies_root": "", "tv_root": "  ", "cleanup": 7, "other_root": 7});
        for settings in ["{}".to_string(), none.to_string()] {
            let pc = with_settings(settings);
            assert_eq!(undo(&pc, true), [""; 0]);
            assert_eq!(names(&data(&pc)), ["mine.txt"]);
        }
        let pc = installed();
        fs::remove_file(data(&pc).join("settings.json")).unwrap();
        assert_eq!(undo(&pc, true), [""; 0], "nothing was ever chosen");
        assert_eq!(names(&data(&pc)), ["mine.txt"]);
    }

    #[test]
    fn settings_that_do_not_say_what_was_chosen_keep_the_data_folder() {
        for settings in [
            &b""[..],
            b"{",
            b"[]",
            b"null",
            b"{\"movies_root\": \"\xff\"}",
            br#"{"movies_root": 7}"#,
            br#"{"staging_root": ["C:\\ProgramData\\lazymkv\\work"]}"#,
            br#"{"tv_root": "work"}"#,
            br#"{"tuning_root": "C:work"}"#,
        ] {
            let pc = with_settings(settings);
            all_stays(&pc, NOT_READ, &String::from_utf8_lossy(settings));
        }
        let pc = installed();
        fs::remove_file(data(&pc).join("settings.json")).unwrap();
        fs::create_dir(data(&pc).join("settings.json")).unwrap();
        all_stays(&pc, NOT_READ, "no file");
    }

    /// Such a path begins at the top of the drive that this program happens to run on.
    #[cfg(windows)]
    #[test]
    fn a_chosen_folder_without_its_drive_keeps_the_data_folder() {
        for root in ["/ProgramData/lazymkv/jobs/films", r"\ProgramData\lazymkv\jobs\films"] {
            all_stays(&with_settings(json!({"movies_root": root}).to_string()), NOT_READ, root);
        }
    }

    /// The reason for settings that do not say which folders the user chose.
    const NOT_READ: &str = "lazymkv could not read which folders you chose";

    /// `undo` leaves the whole data folder for this `reason`, and the rest goes on.
    fn all_stays(pc: &FakePc, reason: &str, why: &str) {
        let line = format!("{DATA_LEFT}{reason}. You find them in {}.", data(pc).display());
        assert_eq!(undo(pc, true), [line], "{why}");
        assert_eq!(names(&data(pc)).len(), DATA_FILES.len() + DATA_FOLDERS.len() + 1, "{why}");
        assert!(data(pc).join("jobs/a/file.txt").exists());
        assert_eq!(names(&app(pc)), ["mine.txt"]);
        assert!(pc.passwords_forgotten());
    }

    /// Where a path leads is not known then, so it may be a folder of the list.
    #[cfg(unix)]
    #[test]
    fn a_chosen_folder_whose_place_cannot_be_read_keeps_the_data_folder() {
        let pc = installed();
        let (one, other) = (app(&pc).with_file_name("one"), app(&pc).with_file_name("other"));
        link(&one, &other);
        link(&other, &one);
        fs::write(data(&pc).join("settings.json"), json!({"tv_root": one.display().to_string()}).to_string()).unwrap();
        all_stays(&pc, &format!("Windows does not say where {} leads", one.display()), "links in a circle");
    }
}
