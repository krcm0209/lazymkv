//! The bind as a library call (agent mode step 5, pull request 1, Task 5): `bind_role` makes a role's command folder
//! as the dev verb `menu bind` always did, so that the verb and the code that starts an agent share one sequence. It
//! checks, makes the folder, prepares the work folder, copies the program and writes the state file last, and a
//! failure removes what it made, last made first (T8-2). Every error is a fixed sentence without a path.

use super::command::{
    bind_checker, bind_explorer, check_bind, check_program, check_scripts, prepare_work, work_taken, Binding, Role,
    COMMAND, LEFTOVER, STATE_FILE,
};
use crate::menu_build::CheckEntry;
use std::io::Write;
use std::path::{Path, PathBuf};

/// What one `bind_role` call binds (SA-1).
pub struct BindPlan<'a> {
    /// The role to bind.
    pub role: Role,
    /// The command folder: made when it does not exist (its parent must); one that exists must be a folder that holds
    /// neither the program's copy nor the state file.
    pub dir: &'a Path,
    /// The file copied into `dir` as `lazymkv-menu` (with the system's suffix).
    pub program: &'a Path,
    /// What the role's sessions are played with.
    pub binding: &'a Binding,
    /// The explorer's sessions, or the checker's runs for each id.
    pub cap: u32,
    /// The checker's map folder.
    pub map: Option<&'a Path>,
    /// The checker's entries, with their label shots.
    pub entries: &'a [CheckEntry],
}

/// Binds the role of `plan` (SA-1): the three checks, the refusals for a command folder or a work folder that is
/// taken, the command folder made, the work folder prepared, the program copied as a new file and made runnable, and
/// the state file written last. A failure after the first thing was made removes what this call made, last made
/// first; a leftover that cannot be removed adds `; a leftover could not be removed` to the reason. Err is a fixed
/// sentence.
pub fn bind_role(plan: &BindPlan) -> Result<(), String> {
    let (role, dir, binding, entries) = (plan.role, plan.dir, plan.binding, plan.entries);
    // Everything that can be refused before anything is made or written is refused here (T8-2, T8-3).
    check_bind(dir, binding, plan.cap, plan.map)?;
    let scripts: Vec<&Path> = entries.iter().map(|entry| entry.script.as_path()).collect();
    check_scripts(binding, &scripts)?;
    check_program(binding, plan.program)?;
    // FW-8: the copy has the command's own name, whatever the given program's file is called.
    let copy = dir.join(format!("{COMMAND}{}", std::env::consts::EXE_SUFFIX));
    let state = dir.join(STATE_FILE);
    let dir_before = std::fs::symlink_metadata(dir).ok();
    if dir_before.as_ref().is_some_and(|meta| !meta.is_dir()) {
        return Err("the command folder cannot be made".to_string());
    }
    if [&copy, &state].iter().any(|path| std::fs::symlink_metadata(path).is_ok()) {
        return Err("the command folder holds the program or the state file already".to_string());
    }
    if work_taken(role, &binding.work) {
        return Err("the work folder already holds a file this bind would write".to_string());
    }
    // From here on, what this call makes is listed, and a failure removes it again, last made first (T8-2).
    let mut made: Vec<Made> = Vec::new();
    let result = (|| {
        if dir_before.is_none() {
            std::fs::create_dir(dir).map_err(|_| "the command folder cannot be made".to_string())?;
            made.push(Made::Folder(dir.to_path_buf()));
        }
        let entry_ids: Vec<String> = entries.iter().map(|entry| entry.id.clone()).collect();
        match prepare_work(role, &binding.work, &entry_ids) {
            Ok(()) => {
                made.push(Made::File(binding.work.join("BRIEF.md")));
                match role {
                    Role::Explorer => made.push(Made::Folder(binding.work.join("scripts"))),
                    Role::Checker => made.push(Made::File(binding.work.join("ids.txt"))),
                }
            }
            Err(error) => return Err(failure(&error, "the work folder cannot be prepared")),
        }
        match copy_program_new(plan.program, &copy) {
            Ok(()) => made.push(Made::File(copy.clone())),
            Err(error) => return Err(failure(&error, "the program cannot be copied")),
        }
        match role {
            Role::Explorer => bind_explorer(&state, binding, plan.cap),
            Role::Checker => bind_checker(&state, binding, plan.cap, entries),
        }
    })();
    result.map_err(|reason| {
        let leftover = if remove_made(&made) { "" } else { LEFTOVER };
        // A reason that already ends in the leftover words (a step could not clean up after itself) is not doubled.
        let said = if reason.ends_with(LEFTOVER) { "" } else { leftover };
        format!("{reason}{said}")
    })
}

/// What one call of `bind_role` made, to be removed again when the bind fails (T8-2).
#[doc(hidden)]
#[derive(Debug, PartialEq)]
pub enum Made {
    /// A folder this call made; removed only when empty.
    Folder(PathBuf),
    /// A file this call made with `create_new`.
    File(PathBuf),
}

/// The reason a step's error gives: `LEFTOVER` words alone when the step could not clean up after itself, else `fixed`.
#[doc(hidden)]
pub fn failure(error: &std::io::Error, fixed: &str) -> String {
    if error.to_string() == LEFTOVER {
        format!("{fixed}{LEFTOVER}")
    } else {
        fixed.to_string()
    }
}

/// Removes what a failed bind made, last made first: a file by `remove_file`, a folder by `remove_dir` (so only an
/// empty one). Gives false when something could not be removed; the rest is still tried. Never touches anything not
/// listed.
#[doc(hidden)]
pub fn remove_made(made: &[Made]) -> bool {
    let mut all = true;
    for item in made.iter().rev() {
        let removed = match item {
            Made::Folder(path) => std::fs::remove_dir(path),
            Made::File(path) => std::fs::remove_file(path),
        };
        all &= removed.is_ok();
    }
    all
}

/// Copies `program` to the new file `to` (never over a file) and makes the copy executable. A partial copy is
/// removed (T8-2); when that fails too the error's text is `LEFTOVER`.
fn copy_program_new(program: &Path, to: &Path) -> std::io::Result<()> {
    let mut source = std::fs::File::open(program)?;
    let mut target = std::fs::OpenOptions::new().write(true).create_new(true).open(to)?;
    let copied = std::io::copy(&mut source, &mut target).and_then(|_| target.flush());
    drop(target);
    match copied.and_then(|()| make_executable(to)) {
        Err(error) if std::fs::remove_file(to).is_ok() => Err(error),
        Err(_) => Err(std::io::Error::other(LEFTOVER)),
        Ok(()) => Ok(()),
    }
}

/// Sets the mode of the copy to `rwxr-xr-x` where the system has modes, whatever the umask or the original had.
#[cfg(unix)]
fn make_executable(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

/// Windows has no such bit: a program's name ends in `.exe`.
#[cfg(not(unix))]
fn make_executable(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu_run::Profile;
    use lazymkv_core::testsupport::Scratch;
    use serde_json::Value;
    use std::fs;

    /// A binding whose runtime file `scratch/runtime.json` exists (it is only read and hashed here), the work folder
    /// `scratch/work` and a small file `scratch/program` as the program.
    fn made_up(scratch: &Scratch) -> (Binding, PathBuf) {
        fs::write(scratch.0.join("runtime.json"), b"{}").unwrap();
        fs::write(scratch.0.join("program"), b"a small made-up program").unwrap();
        let binding = Binding {
            runtime: scratch.0.join("runtime.json"),
            disc: "d01".to_string(),
            job: "job".to_string(),
            folder: "explorer-1".to_string(),
            work: scratch.0.join("work"),
            profile: Profile {
                region: "A".to_string(),
                country: "us".to_string(),
                menu_lang: "eng".to_string(),
                audio_lang: "eng".to_string(),
                pg_lang: "eng".to_string(),
            },
            maxsec: 300,
            places: None,
        };
        (binding, scratch.0.join("program"))
    }

    fn explorer_plan<'a>(dir: &'a Path, program: &'a Path, binding: &'a Binding) -> BindPlan<'a> {
        BindPlan { role: Role::Explorer, dir, program, binding, cap: 3, map: None, entries: &[] }
    }

    fn copy_name() -> String {
        format!("{COMMAND}{}", std::env::consts::EXE_SUFFIX)
    }

    #[test]
    fn bind_role_makes_the_folder_the_copy_the_work_files_and_the_state() {
        let scratch = Scratch::new("bind-role-explorer");
        let (binding, program) = made_up(&scratch);
        let dir = scratch.0.join("cmd");
        bind_role(&explorer_plan(&dir, &program, &binding)).unwrap();
        assert_eq!(fs::read(dir.join(copy_name())).unwrap(), b"a small made-up program");
        assert!(dir.join(STATE_FILE).is_file());
        assert!(binding.work.join("BRIEF.md").is_file() && binding.work.join("scripts").is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(dir.join(copy_name())).unwrap().permissions().mode() & 0o777, 0o755);
        }
        let state: Value = serde_json::from_slice(&fs::read(dir.join(STATE_FILE)).unwrap()).unwrap();
        assert_eq!(state["cap"], 3);
    }

    #[test]
    fn the_state_is_written_last() {
        let scratch = Scratch::new("bind-role-state-last");
        let (binding, _) = made_up(&scratch);
        let dir = scratch.0.join("cmd");
        let absent = scratch.0.join("no-such-program");
        let error = bind_role(&explorer_plan(&dir, &absent, &binding)).unwrap_err();
        assert_eq!(error, "the program cannot be copied");
        assert!(!dir.join(STATE_FILE).exists());
        assert!(!dir.exists(), "the command folder is removed again");
        assert!(!binding.work.join("BRIEF.md").exists() && !binding.work.join("scripts").exists());
    }

    #[test]
    fn an_existing_command_folder_is_refused_and_left_alone() {
        let scratch = Scratch::new("bind-role-taken");
        let (binding, program) = made_up(&scratch);
        let dir = scratch.0.join("cmd");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join(copy_name()), b"mine").unwrap();
        let error = bind_role(&explorer_plan(&dir, &program, &binding)).unwrap_err();
        assert_eq!(error, "the command folder holds the program or the state file already");
        assert_eq!(fs::read(dir.join(copy_name())).unwrap(), b"mine");
        assert!(!dir.join(STATE_FILE).exists() && !binding.work.exists());
    }

    #[test]
    fn a_checkers_entries_keep_their_label_shots() {
        let scratch = Scratch::new("bind-role-checker");
        let (mut binding, program) = made_up(&scratch);
        binding.folder = "checker-1".to_string();
        let map = scratch.0.join("map");
        fs::create_dir_all(&map).unwrap();
        let entries = [
            CheckEntry { id: "c001".to_string(), script: map.join("c001.txt"), label_shot: Some("a1".to_string()) },
            CheckEntry { id: "c002".to_string(), script: map.join("c002.txt"), label_shot: None },
        ];
        let dir = scratch.0.join("cmd");
        let plan = BindPlan {
            role: Role::Checker,
            dir: &dir,
            program: &program,
            binding: &binding,
            cap: 2,
            map: Some(&map),
            entries: &entries,
        };
        bind_role(&plan).unwrap();
        let state: Value = serde_json::from_slice(&fs::read(dir.join(STATE_FILE)).unwrap()).unwrap();
        assert_eq!(state["entries"]["c001"]["label_shot"], "a1");
        assert_eq!(state["entries"]["c002"]["label_shot"], Value::Null);
        assert_eq!(fs::read_to_string(binding.work.join("ids.txt")).unwrap(), "c001\nc002\n");
    }
}
