//! The desktop app's two tasks in Task Scheduler (its design, part 7.1; Ruling SH-R13): `engine`, which starts the
//! engine at sign-in, and `app`, which starts the app with raised rights when it is asked to. Here is what needs no
//! Windows call, compiled and tested on every system: the XML of a task, the check of the program it starts, the order
//! of the steps, how a task stands, and the bounds on a call to Task Scheduler, on a run of schtasks.exe and on a
//! program of the user. `win::SchTasks` puts them together.

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::security::{task_sddl, tasks_folder_sddl};
use crate::setup::TaskThere;
use crate::tray::fit_units;
use crate::{did_not_answer, within, Host, ProcessGuard, Spawn, UserSpawn, UserStarter, APP_PROGRAM};

/// One of the two tasks. Def: the desktop app's shell, task 5. Use: the same, task 9.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskKind {
    /// Starts the engine 30 seconds after the user signs in.
    Engine,
    /// Starts the desktop app with raised rights, only when it is asked to.
    App,
}

impl TaskKind {
    /// The task's name in its folder of Task Scheduler.
    fn name(self) -> &'static str {
        match self {
            TaskKind::Engine => "engine",
            TaskKind::App => "app",
        }
    }

    /// The file name of the program it starts.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn program(self) -> &'static str {
        match self {
            TaskKind::Engine => "lazymkv-engine.exe",
            TaskKind::App => APP_PROGRAM,
        }
    }
}

/// Why `Autostart::run` started nothing. Def: the desktop app's shell, task 5. Use: the same, task 9.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunError {
    /// Task Scheduler has no such task, or does not show it to this program.
    Missing,
    /// It is there and was not started, or schtasks.exe gave no answer. The text says why.
    Failed(String),
}

/// What `Autostart::state` finds. Def: the desktop app's engine part, task 10. Use: the self-test's `start_at_sign_in`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskState {
    /// The task is there and switched on.
    Ready,
    /// The task is there and does not start by itself: it or each of its triggers is switched off, or it is the
    /// engine's and has no trigger.
    Off,
    /// Task Scheduler answered, and schtasks.exe did not find the task.
    Missing,
}

/// The tasks that belong together. Tests and the trial program have a set of their own.
/// Def: the desktop app's shell, task 5. Use: the same, task 9.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskSet {
    /// Their folder in Task Scheduler.
    pub folder: String,
    /// Which of the two there are.
    pub kinds: Vec<TaskKind>,
    /// The full name of an older task that they replace.
    pub earlier: Option<String>,
}

impl TaskSet {
    /// The tasks of the released app, which replace the engine's task that a developer's script made before the
    /// installer.
    /// Def: the desktop app's shell, task 5. Use: the same, task 9.
    pub fn release() -> TaskSet {
        TaskSet {
            folder: "lazymkv".into(),
            kinds: vec![TaskKind::Engine, TaskKind::App],
            earlier: Some("lazymkv-engine".into()),
        }
    }
}

/// Why nothing is installed over an earlier task whose arguments name a data folder: the new one would use the usual
/// folder. Def: the installer's tasks, task 2. Use: `TaskSet::install`; the installer's tasks, task 5.
pub const DATA_OF_ITS_OWN: &str =
    "This PC starts lazymkv with a data folder of its own. Remove the task lazymkv-engine first.";

/// The steps. `service` is Task Scheduler itself, and `call` runs schtasks.exe with the arguments it is given.
#[cfg_attr(not(windows), allow(dead_code))]
impl TaskSet {
    /// The full name of the task `kind`.
    fn task(&self, kind: TaskKind) -> String {
        format!(r"{}\{}", self.folder, kind.name())
    }

    /// The full names of the set's own tasks: the engine's, or all others.
    fn own(&self, engines: bool) -> impl Iterator<Item = String> + '_ {
        let kinds = self.kinds.iter().filter(move |&&kind| (kind == TaskKind::Engine) == engines);
        kinds.map(|&kind| self.task(kind))
    }

    /// Makes the tasks of `specs`, which are one user's, in place of tasks of the same names, and then removes the
    /// earlier task. It looks first and changes nothing until then (TS-R3): an earlier task with a data folder of its
    /// own ends it, and so does a folder that is not ours and holds something else.
    ///
    /// The folder is made with our rights. One that is there with others is emptied of our tasks, removed and made
    /// anew, since whoever made it could still change it. In one that is ours nothing else matters (TS-R5).
    ///
    /// Windows gives a task its owner and access list only when it makes it: a registration over a task that is there
    /// replaces the content and leaves both, so whoever made that one could still change ours. So each task is removed
    /// first and then made anew (Ruling SH-E23), and `TaskService::register` refuses a name that is taken: a task that
    /// another program puts in between is an error, never taken over and not tried again. Removing a task does not end
    /// the program that it started (Microsoft's page of `schtasks /delete`), so a repair disturbs neither a working
    /// engine nor the app that does the repair.
    ///
    /// The engine's task comes after the others, so in a folder of ours nothing of it is touched when one of them
    /// cannot be made, and the earlier task goes last. A folder that is not ours loses all our tasks first, the
    /// engine's as the last one. From the removal of the engine's task until it is made again only the earlier task, if
    /// there is one, starts an engine at sign-in. That stays so until the next installation when it cannot be made, and
    /// perhaps when making it ends with a positive code, such as SCHED_S_SOME_TRIGGERS_FAILED, which is an error here:
    /// the new task is there then and may not start at sign-in. Two such tasks are left when only the last removal
    /// fails, or when the engine's registration gave no answer in time and is done later all the same.
    ///
    /// Err names the step that failed and, when a task could not be made, what follows from it. It ends with the other
    /// tasks of ours that went with a folder that was not ours and are still missing.
    pub(crate) fn install(&self, specs: &[TaskSpec], service: &dyn TaskService) -> Result<(), String> {
        let mut missing = Vec::new();
        self.make(specs, service, &mut missing).map_err(|error| match &missing[..] {
            [] => error,
            _ => format!("{error}; now missing: {}", missing.join(", ")),
        })
    }

    /// The steps of `install`. `missing` always holds the tasks that `empty` removed and that are not made anew yet,
    /// but not the one that an error about its registration names.
    fn make(&self, specs: &[TaskSpec], service: &dyn TaskService, missing: &mut Vec<String>) -> Result<(), String> {
        // Without a task there is nothing to make, and nobody to make the folder for.
        let Some(user) = specs.first().map(|spec| &spec.user_sid) else { return Ok(()) };
        self.refuse_other_data(service)?;
        let make_folder = || {
            let made = service.make_folder(&self.folder, &tasks_folder_sddl(user));
            made.map_err(|error| self.folder_failed("made", &error))
        };
        match self.look_at_folder(service)? {
            None => make_folder()?,
            Some(folder) if folder.ours => {}
            Some(folder) => {
                self.empty(&folder, service, missing)?;
                if !self.remove_folder(service)? {
                    // It may also be a folder with the name of one of our tasks.
                    return Err(self.not_ours("that Windows does not show"));
                }
                make_folder()?;
            }
        }
        let (engine, others): (Vec<&TaskSpec>, Vec<&TaskSpec>) =
            specs.iter().partition(|spec| spec.kind == TaskKind::Engine);
        for spec in others.into_iter().chain(engine) {
            let task = self.task(spec.kind);
            remove(service, &task)?;
            missing.retain(|name| *name != task);
            service.register(&task, &task_xml(spec), &task_sddl(spec.kind, &spec.user_sid)).map_err(|error| {
                // No promise that it helps: the name may be taken by something that cannot be removed.
                let gone = "the task is now missing, or not to be relied on: install again, and if that fails too, \
                            remove the task by hand in Task Scheduler first";
                format!("registering the task {task}: {error}; {gone}")
            })?;
        }
        self.earlier.as_deref().map_or(Ok(()), |earlier| remove(service, earlier))
    }

    /// Removes the set's tasks, the earlier one too, and then their folder, each if it is there. The engine's task is
    /// the last one (TS-R6): when one cannot be removed, nothing more is done, and the engine's is most likely still
    /// there to start the engine again. A folder that holds something else stays, which is no failure: nothing of
    /// lazymkv is left in it. Err names the step that failed, and says so when only the folder is left.
    pub(crate) fn uninstall(&self, service: &dyn TaskService) -> Result<(), String> {
        for task in self.own(false).chain(self.earlier.clone()).chain(self.own(true)) {
            remove(service, &task)?;
        }
        let folder = self.look_at_folder(service).and_then(|folder| match folder {
            // It stays too when it holds something that Windows does not show.
            Some(folder) if folder.holds.is_empty() => self.remove_folder(service).map(|_gone| ()),
            _ => Ok(()),
        });
        folder.map_err(|error| format!("{error}; its tasks are removed"))
    }

    /// Err when the earlier task starts the engine with a data folder of its own, or when that is not known: Windows
    /// does not give the task, and then it could not be removed later either (TS-R8), or its XML is not read to its
    /// end.
    fn refuse_other_data(&self, service: &dyn TaskService) -> Result<(), String> {
        let Some(earlier) = &self.earlier else { return Ok(()) };
        let Some(xml) = service.xml(earlier).map_err(|detail| not_removed(earlier, &detail))? else { return Ok(()) };
        if data_of_its_own(earlier, &xml)? {
            return Err(DATA_OF_ITS_OWN.to_string());
        }
        Ok(())
    }

    /// The set's tasks that are there, the earlier one last. `sid_of` gives the SID of the account of a name, None when
    /// there is no such account, and Err with Windows' code when that is not known. Then the name can still be that of
    /// this program's own account, whose SID and full name `own` gives. Err when Windows does not give one of the
    /// tasks, or its XML is not read to its end: `setup check` must not take such a task for one that is not there.
    /// Def: the installer's tasks, task 5. Use: `win::ThisPc`.
    pub(crate) fn there(
        &self,
        service: &dyn TaskService,
        sid_of: &dyn Fn(&str) -> Result<Option<String>, u32>,
        own: &dyn Fn() -> Option<(String, String)>,
    ) -> Result<Vec<TaskThere>, String> {
        let mut found = Vec::new();
        for name in self.own(true).chain(self.own(false)).chain(self.earlier.clone()) {
            let Some(xml) = service.xml(&name)? else { continue };
            let other_data_folder = if self.earlier.as_ref() == Some(&name) {
                data_of_its_own(&name, &xml)?
            } else {
                read_to_its_end(&name, &xml)?;
                false
            };
            let user_sid = text_of(&xml, "Principal", "UserId").and_then(|user| {
                if user.starts_with("S-1-") {
                    return Some(user);
                }
                sid_of(&user).unwrap_or_else(|_| {
                    let own = own().filter(|(_, name)| name.to_lowercase() == user.to_lowercase());
                    Some(own.map_or(user, |(sid, _)| sid))
                })
            });
            found.push(TaskThere { name, user_sid, other_data_folder });
        }
        Ok(found)
    }

    /// Removes our tasks from `folder`, which is not ours, and adds each one that was there to `missing`. Err, before
    /// anything is changed, when it holds something else.
    fn empty(&self, folder: &TasksFolder, service: &dyn TaskService, missing: &mut Vec<String>) -> Result<(), String> {
        let ours: Vec<String> = self.own(false).chain(self.own(true)).collect();
        // Windows finds a task without regard to case.
        let is = |task: &String, name: &String| task.eq_ignore_ascii_case(&format!(r"{}\{name}", self.folder));
        let mut others: Vec<&str> =
            folder.holds.iter().filter(|name| !ours.iter().any(|task| is(task, name))).map(String::as_str).collect();
        if !others.is_empty() {
            others.sort_unstable();
            return Err(self.not_ours(&format!("else: {}", others.join(", "))));
        }
        for task in ours {
            remove(service, &task)?;
            if folder.holds.iter().any(|name| is(&task, name)) {
                missing.push(task);
            }
        }
        Ok(())
    }

    /// What the set's folder is like; None when it is not there.
    fn look_at_folder(&self, service: &dyn TaskService) -> Result<Option<TasksFolder>, String> {
        service.folder(&self.folder).map_err(|error| self.folder_failed("looked at", &error))
    }

    /// Removes the set's folder. False when it stays because it is not empty.
    fn remove_folder(&self, service: &dyn TaskService) -> Result<bool, String> {
        service.delete_folder(&self.folder).map_err(|error| self.folder_failed("removed", &error))
    }

    /// The error for a step with the set's folder.
    fn folder_failed(&self, what: &str, error: &str) -> String {
        format!("the folder {} in Task Scheduler could not be {what}: {error}", self.folder)
    }

    /// The error for a folder that must be made anew and holds something `held`.
    fn not_ours(&self, held: &str) -> String {
        format!("the folder {} in Task Scheduler is not lazymkv's own, and it holds something {held}", self.folder)
    }

    /// The names under which `start` looks for the task `kind`: the set's own, then, for the engine's only, the
    /// earlier one, which starts no app.
    fn names(&self, kind: TaskKind) -> impl Iterator<Item = String> {
        let earlier = self.earlier.clone().filter(|_| kind == TaskKind::Engine);
        std::iter::once(self.task(kind)).chain(earlier)
    }

    /// Asks Task Scheduler to start the task `kind`: the set's own or, for the engine's, else the earlier one
    /// (SP-R4). Ok says that it took the request, not that the program runs.
    pub(crate) fn start(&self, kind: TaskKind, call: Call) -> Result<(), RunError> {
        for task in self.names(kind) {
            if is_there(call, &task).map_err(RunError::Failed)? {
                let what = format!("the task {task} could not be started");
                return step(call, &what, &["/Run", "/TN", &task]).map_err(RunError::Failed);
            }
        }
        Err(RunError::Missing)
    }

    /// How the set's own task `kind` stands; the earlier one does not count (IN-R25). The one that is there is then
    /// read, since only its XML says whether it is switched off. Err when that is not known: a task that the lookup
    /// did not find is missing only when `look` then says that Task Scheduler answers.
    pub(crate) fn state(&self, kind: TaskKind, call: Call, look: Look) -> Result<TaskState, String> {
        let task = self.task(kind);
        if !is_known(call, &task)? {
            let unknown = |error| format!("it is not known whether the task {task} is there: {error}");
            return look().map(|()| TaskState::Missing).map_err(unknown);
        }
        let xml = xml_of(call, &task).map_err(|error| format!("the task {task} could not be read: {error}"))?;
        let never = kind == TaskKind::Engine && xml.triggers_off.is_empty();
        Ok(if xml.off() || never { TaskState::Off } else { TaskState::Ready })
    }
}

/// What the XML of a task says of its switches. Two places count: `Enabled` directly in `Settings`, and directly in a
/// trigger. What is not said there is on.
#[derive(Default)]
struct Switches {
    /// Whether the task itself is off.
    task_off: bool,
    /// Whether each trigger is off.
    triggers_off: Vec<bool>,
    /// Whether one of these switches has a value that is neither on nor off.
    odd: bool,
    /// Whether the text is one task from its beginning to its end.
    whole: bool,
}

impl Switches {
    /// Reads `xml`, which may also be a part of a task that begins with `Settings` or with a trigger.
    fn of(xml: &str) -> Switches {
        let mut found = Switches::default();
        let whole = read(xml, |open, ended| match (open, ended) {
            ([around @ .., "Enabled"], Some(text)) => found.switch(around, text),
            (_, None) if is_trigger(open) => found.triggers_off.push(false),
            _ => {}
        });
        Switches { whole, ..found }
    }

    /// Takes the value of an `Enabled` directly in the innermost of the elements `open`, if that is one of the two
    /// places that count.
    fn switch(&mut self, open: &[&str], value: &str) {
        let off = match open {
            ["Settings"] | ["Task", "Settings"] => Some(&mut self.task_off),
            _ if is_trigger(open) => self.triggers_off.last_mut(),
            _ => None,
        };
        match (off, value.trim()) {
            (None, _) | (_, "true" | "1") => {}
            (Some(off), "false" | "0") => *off = true,
            _ => self.odd = true,
        }
    }

    /// Whether the task or each of its triggers is switched off. A task without a trigger is not.
    fn off(&self) -> bool {
        self.task_off || (!self.triggers_off.is_empty() && self.triggers_off.iter().all(|&off| off))
    }
}

/// Reads `xml` up to its end or to the first tag that does not fit. It knows as much of XML as Task Scheduler writes,
/// and passes over comments and the like. `seen` gets each element twice, with the names of the elements around it and
/// its own as the last one: with None where it begins, and where it ends with the text since the last start tag, which
/// is all of its text when it holds no other element. True when `xml` is one task from its beginning to its end.
fn read(xml: &str, mut seen: impl FnMut(&[&str], Option<&str>)) -> bool {
    let (mut open, mut text, mut whole) = (Vec::new(), String::new(), false);
    let mut rest = xml;
    while let Some((before, tag)) = rest.split_once('<') {
        text.push_str(before);
        let passed = [("?", "?>"), ("!--", "-->"), ("![CDATA[", "]]>")]
            .into_iter()
            .find_map(|(start, end)| tag.strip_prefix(start).map(|inside| inside.split_once(end)));
        if let Some(passed) = passed {
            let Some((_, after)) = passed else { return false };
            rest = after;
            continue;
        }
        let Some(end) = tag_end(tag) else { return false };
        let inside = &tag[..end];
        rest = &tag[end + 1..];
        if let Some(name) = inside.strip_prefix('/').map(str::trim_end) {
            if open.last() != Some(&name) {
                return false;
            }
            seen(&open, Some(&text));
            open.pop();
            whole = open.is_empty() && name == "Task";
        } else {
            open.push(inside.trim_end_matches('/').split_whitespace().next().unwrap_or_default());
            text.clear();
            whole = false;
            seen(&open, None);
            if inside.ends_with('/') {
                seen(&open, Some(""));
                open.pop();
            }
        }
    }
    whole
}

/// The text of the first element `name` directly in an element `parent`, with the letters that XML writes in another
/// way read back. None when there is none. Def: the installer's tasks, task 2. Use: the same; task 5.
pub(crate) fn text_of(xml: &str, parent: &str, name: &str) -> Option<String> {
    let mut found = None;
    read(xml, |open, ended| {
        if let (None, [.., around, own], Some(text)) = (&found, open, ended) {
            if *around == parent && *own == name {
                found = Some(text.to_string());
            }
        }
    });
    // `&amp;` is the last one, so that `&amp;lt;` becomes `&lt;` and no more.
    let letters = [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&apos;", "'"), ("&amp;", "&")];
    found.map(|text| letters.iter().fold(text, |text, (written, letter)| text.replace(written, letter)))
}

/// Whether the earlier task `task`, whose content is `xml`, starts the engine with a data folder of its own. Err when
/// that is not known, since `xml` is not read to its end. Def: the installer's tasks, task 5, out of
/// `TaskSet::install`. Use: the same and `TaskSet::there`, which so judge it alike.
fn data_of_its_own(task: &str, xml: &str) -> Result<bool, String> {
    if text_of(xml, "Exec", "Arguments").is_some_and(|arguments| other_data_folder(&arguments)) {
        return Ok(true);
    }
    read_to_its_end(task, xml).map(|()| false)
}

/// Err when `xml`, the content of the task `task`, is not one whole task.
fn read_to_its_end(task: &str, xml: &str) -> Result<(), String> {
    if read(xml, |_, _| {}) {
        Ok(())
    } else {
        Err(format!("the task {task} could not be read to its end"))
    }
}

/// Whether these arguments of an engine name a data folder (TS-R7), in any way that the engine reads (`Args` of
/// lazymkv-dev): in quotes, with `=`, or as a beginning of the word such as `--dat`, since no other word of the engine
/// begins so. Def: the installer's tasks, task 2. Use: the same; task 5.
pub(crate) fn other_data_folder(arguments: &str) -> bool {
    let words = arguments.replace('"', "");
    let mut flags = words.split_whitespace().map(|word| word.split('=').next().unwrap_or_default());
    flags.any(|flag| flag.len() > "--".len() && "--data".starts_with(flag))
}

/// Whether the innermost of the elements `open` is a trigger. All have names such as `LogonTrigger`, which only a part
/// of a task needs.
fn is_trigger(open: &[&str]) -> bool {
    match open {
        ["Task", "Triggers", _] => true,
        [name] => name.ends_with("Trigger"),
        _ => false,
    }
}

/// Where the `>` is that ends `tag`. One in the value of an attribute does not.
fn tag_end(tag: &str) -> Option<usize> {
    let mut quote = None;
    tag.bytes().position(|byte| {
        match quote {
            Some(open) if byte == open => quote = None,
            None if matches!(byte, b'"' | b'\'') => quote = Some(byte),
            _ => {}
        }
        quote.is_none() && byte == b'>'
    })
}

/// What a folder in Task Scheduler is like. Def: the installer's tasks, task 1. Use: the same, task 2.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TasksFolder {
    /// Whether Administrators or Windows own it and an ordinary program of the user may not write to it (TS-R4).
    pub(crate) ours: bool,
    /// The names of the tasks in it, the hidden ones too, and of the folders. A task that administrators may not read
    /// is not among them, but Windows still refuses to remove its folder.
    pub(crate) holds: Vec<String>,
}

/// Task Scheduler itself. A name is a path without the first backslash, such as `lazymkv\engine`. Err names the step
/// that failed and its code, or says that no answer came in time.
/// Def: the installer's tasks, task 1. Use: the same, task 2.
pub(crate) trait TaskService {
    /// The content of a task; None when it is not there.
    fn xml(&self, task: &str) -> Result<Option<String>, String>;
    /// Makes a task with this content and this descriptor. Err when there is one of that name, which stays as it was.
    fn register(&self, task: &str, xml: &str, sddl: &str) -> Result<(), String>;
    /// Ok also when it is not there.
    fn delete(&self, task: &str) -> Result<(), String>;
    /// None when it is not there.
    fn folder(&self, name: &str) -> Result<Option<TasksFolder>, String>;
    /// Err when there is one of that name.
    fn make_folder(&self, name: &str, sddl: &str) -> Result<(), String>;
    /// True when it was removed, and false when it stays because it is not empty. Err for everything else, also when it
    /// is not there.
    fn delete_folder(&self, name: &str) -> Result<bool, String>;
}

/// One run of schtasks.exe with these arguments. Err when it could not be started or did not end by itself.
type Call<'a> = &'a dyn Fn(&[&str]) -> Result<Ended, String>;

/// Asks Task Scheduler itself for an answer, without schtasks.exe. Err when none came, with the step that failed.
type Look<'a> = &'a dyn Fn() -> Result<(), String>;

/// Whether Task Scheduler has the task `task`. schtasks.exe tells by its exit code alone, which does not say why.
fn is_there(call: Call, task: &str) -> Result<bool, String> {
    let ended = call(&["/Query", "/TN", task]).map_err(|error| format!("the task {task} was not looked up: {error}"))?;
    Ok(ended.code == Some(0))
}

/// As `is_there`, but strict: any end other than 0 and 1 is an error. schtasks.exe ends with 1 when it does not know
/// the task, and may do so too when Task Scheduler does not answer, so false alone does not say that the task is
/// missing.
fn is_known(call: Call, task: &str) -> Result<bool, String> {
    let what = format!("the task {task} was not looked up");
    let ended = call(&["/Query", "/TN", task]).map_err(|error| format!("{what}: {error}"))?;
    match ended.code {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(format!("{what}: {}", ended.how())),
    }
}

/// What the XML of the task `task` says of its switches. Err when it does not come, is too long or is not whole, or
/// when a switch has a value that is neither on nor off.
fn xml_of(call: Call, task: &str) -> Result<Switches, String> {
    let ended = call(&["/Query", "/TN", task, "/XML"])?;
    if ended.code != Some(0) {
        return Err(ended.how());
    }
    if ended.output.len() > MOST_XML {
        return Err(format!("its XML is longer than {MOST_XML} bytes"));
    }
    let switches = Switches::of(&letters(&ended.output));
    if !switches.whole {
        Err("its XML is not whole".into())
    } else if switches.odd {
        Err("a switch in its XML is neither on nor off".into())
    } else {
        Ok(switches)
    }
}

/// The text of an XML that schtasks.exe wrote. Its first line names UTF-16 in any case, but it is written in the
/// letters of the console, of which only the plain ones are sure to be right, unless a byte order mark says that it
/// really is UTF-16. The plain ones are enough here, since every tag has only those.
fn letters(output: &[u8]) -> String {
    let utf_16 = |bytes: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes.chunks_exact(2).map(|pair| unit([pair[0], pair[1]])).collect();
        String::from_utf16_lossy(&units)
    };
    match output {
        [0xFF, 0xFE, text @ ..] => utf_16(text, u16::from_le_bytes),
        [0xFE, 0xFF, text @ ..] => utf_16(text, u16::from_be_bytes),
        _ => String::from_utf8_lossy(output).into_owned(),
    }
}

/// Removes the task `task` if it is there.
fn remove(service: &dyn TaskService, task: &str) -> Result<(), String> {
    service.delete(task).map_err(|detail| not_removed(task, &detail))
}

/// The error for a task that is in the way and stays (TS-R8), with Windows' reason.
fn not_removed(task: &str, detail: &str) -> String {
    format!("Windows does not let lazymkv remove the task {task}. ({detail})")
}

/// One call that must succeed. Err begins with `what`.
fn step(call: Call, what: &str, arguments: &[&str]) -> Result<(), String> {
    let ended = call(arguments).map_err(|error| format!("{what}: {error}"))?;
    if ended.code == Some(0) {
        Ok(())
    } else {
        Err(format!("{what}: {}", ended.how()))
    }
}

/// What one task starts, and for whom. Def: the desktop app's shell, task 5. Use: `task_xml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskSpec {
    /// Which task it is.
    pub kind: TaskKind,
    /// The program, as a full Windows path.
    pub program: PathBuf,
    /// Its arguments, as the text of a command line.
    pub arguments: String,
    /// The SID (security identifier) of the user whose task it is, in its string form.
    pub user_sid: String,
}

/// The task `spec` in the XML of Task Scheduler (Microsoft's MS-TSCH, part 2.5, version 1.2, which Windows knows since
/// Vista). It names UTF-16, since it is handed over as a text of Windows. The order of the elements matters inside a
/// trigger only, where the schema has a sequence. Both tasks run in the user's own session with the highest rights, on
/// a battery too and without the usual end after three days. The engine's starts 30 seconds after sign-in, with
/// priority 7, one at a time. The app's has no trigger, priority 5, which is
/// normal (Ruling SH-R5), and allows a second instance, which shows the window of the first (Ruling SH-R4). The
/// descriptor is the one that the registration gets as well. Def: the desktop app's shell, task 5. Use:
/// `TaskSet::install`.
pub fn task_xml(spec: &TaskSpec) -> String {
    let program = spec.program.to_string_lossy();
    // Not Path::parent, which knows no backslash on Linux and macOS.
    let folder = xml_text(program.rsplit_once('\\').map_or("", |(folder, _)| folder));
    let (program, arguments, user) = (xml_text(&program), xml_text(&spec.arguments), xml_text(&spec.user_sid));
    let descriptor = xml_text(&task_sddl(spec.kind, &spec.user_sid));
    let (trigger, instances, priority) = match spec.kind {
        TaskKind::Engine => {
            let at_sign_in = format!(
                "<LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId><Delay>PT30S</Delay></LogonTrigger>"
            );
            (at_sign_in, "IgnoreNew", 7)
        }
        TaskKind::App => (String::new(), "Parallel", 5),
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\
         <Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\
         <RegistrationInfo><SecurityDescriptor>{descriptor}</SecurityDescriptor></RegistrationInfo>\
         <Triggers>{trigger}</Triggers>\
         <Principals><Principal id=\"Author\"><UserId>{user}</UserId>\
         <LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>\
         <Settings><MultipleInstancesPolicy>{instances}</MultipleInstancesPolicy>\
         <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\
         <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\
         <ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>{priority}</Priority></Settings>\
         <Actions Context=\"Author\"><Exec><Command>{program}</Command><Arguments>{arguments}</Arguments>\
         <WorkingDirectory>{folder}</WorkingDirectory></Exec></Actions></Task>"
    )
}

/// `text` as the text of an XML element.
fn xml_text(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Refuses `program` when a program without raised rights could change it, or a folder above it up to, not including,
/// the drive's root (Ruling SH-R13): it could then put its own in place and start that with the highest rights, without
/// a question. Err names the file or folder and ends there, so that the caller adds what it does not do then: no task
/// is made for the program, or the engine does not start it (`win::DesktopApp`).
///
/// Only a path that begins with a drive and a backslash is accepted, since of another the folders above it are not
/// known. One that Windows would not take as it is written is refused too: Task Scheduler puts the values of variables,
/// which a program of the user can set, in place of `%NAME%`, puts others in place of `$(Arg0)`, and makes one `$` of
/// `$$` (MS-TSCH, part 2.5.9); and `/` counts as a backslash.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn refuse_changeable(program: &Path, host: &dyn Host) -> Result<(), String> {
    /// Where the first backslash is, the one of the drive's root.
    const ROOT: usize = 2;
    let mut path = program.to_str().ok_or_else(|| format!("the path {} is not Unicode", program.display()))?;
    if !matches!(path.as_bytes(), [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic()) {
        return Err(format!("{path} is not a full path on a drive"));
    }
    if let Some(part) = ["%", "$(", "$$", "/"].into_iter().find(|&part| path.contains(part)) {
        return Err(format!("{path} holds {part}"));
    }
    loop {
        if host.user_writable(Path::new(path)) {
            return Err(format!("an ordinary program could change {path}"));
        }
        match path.rfind('\\') {
            Some(end) if end > ROOT => path = &path[..end],
            _ => return Ok(()),
        }
    }
}

/// What a step of Windows that gave the result code `code` (an HRESULT) reports, with the code as Windows writes it.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn step_failed(step: &str, code: i32) -> String {
    format!("{step} failed with {code:#010x}")
}

/// Whether the result code `code` (an HRESULT) of a look for something, or of its removal, says that it is not there:
/// 0x80070002 (no such file) or 0x80070003 (no such path). Every other failure leaves that open (TS-R2).
/// Def: the installer's tasks, task 1. Use: `win::task_service`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn is_not_there(code: i32) -> bool {
    matches!(code as u32, 0x8007_0002 | 0x8007_0003)
}

/// What `call` gives, run on a thread of its own. After `limit` it is an error that leaves open what happened, since a
/// call to Task Scheduler cannot be taken back and may still end later.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn answer_within<T: Send + 'static>(
    limit: Duration,
    call: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    within(limit, call).unwrap_or_else(|| {
        let silent = did_not_answer("Task Scheduler", limit);
        Err(format!("{silent}, so it is not known what came of it"))
    })
}

/// How a program ended, and what it said.
#[derive(Debug)]
pub(crate) struct Ended {
    /// Its exit code; None when it ended without one.
    pub(crate) code: Option<i32>,
    /// What it wrote, as `one_line` makes it.
    pub(crate) said: String,
    /// What it wrote to standard output, its first `MOST_OUTPUT` bytes.
    pub(crate) output: Vec<u8>,
}

impl Ended {
    /// How schtasks.exe ended and what it said, for the text of an error.
    fn how(&self) -> String {
        let how = self.code.map_or("without a code".to_string(), |code| format!("with code {code}"));
        format!("schtasks.exe ended {how}: {}", self.said)
    }
}

/// The longest XML of a task that is read, in bytes, far longer than one of ours.
const MOST_XML: usize = 64 * 1024;
/// How much of standard output `run_to_end` keeps: one byte more, so that a longer XML shows.
const MOST_OUTPUT: usize = MOST_XML + 1;
/// How much of each stream it uses for `said`.
const MOST_SAID: usize = 4096;

/// Starts `spawn` through `guard` and waits for its end. Both its streams are read all the time, so it never waits on a
/// full pipe. After `limit` it is ended, and that is an error, as is a program that does not start.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn run_to_end(guard: &dyn ProcessGuard, spawn: &Spawn, limit: Duration) -> Result<Ended, String> {
    let name = spawn.program.file_name().unwrap_or_default().to_string_lossy();
    let mut child = guard.spawn(spawn).map_err(|error| format!("{name} could not be started: {error}"))?;
    let killer = child.killer();
    let to_its_end = move || {
        let errors = child.take_stderr();
        let errors = std::thread::spawn(move || beginning(errors, MOST_SAID));
        let output = beginning(child.take_stdout(), MOST_OUTPUT);
        let said = one_line(&errors.join().unwrap_or_default(), &output[..output.len().min(MOST_SAID)]);
        child.wait().map(|code| Ended { code, said, output })
    };
    match within(limit, to_its_end) {
        Some(ended) => ended.map_err(|error| format!("the end of {name} could not be read: {error}")),
        None => {
            let ended = if killer.kill().is_ok() { "was ended" } else { "could not be ended" };
            Err(format!("{} and {ended}", did_not_answer(&name, limit)))
        }
    }
}

/// Starts `spawn` through `starter` and waits for its end: its exit code, or None when it did not end within `most` and
/// was ended. Def: the installer's tasks, task 7. Use: `win::ThisPc`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn run_as_user(starter: &dyn UserStarter, spawn: &UserSpawn, most: Duration) -> Result<Option<i32>, String> {
    let mut child = starter.start(spawn).map_err(|error| error.to_string())?;
    let killer = child.killer();
    match within(most, move || child.wait()) {
        Some(Ok(Some(code))) => Ok(Some(code)),
        Some(Ok(None)) => Err("it ended without a code".to_string()),
        Some(Err(error)) => Err(format!("its end could not be read: {error}")),
        None => {
            killer.kill().map_err(|error| format!("it did not end and could not be ended: {error}"))?;
            Ok(None)
        }
    }
}

/// The first `most` bytes of `stream`, which is read to its end.
fn beginning(mut stream: Box<dyn Read + Send>, most: usize) -> Vec<u8> {
    let mut kept = Vec::new();
    // An error ends the reading; what came before it is kept.
    let _ = stream.by_ref().take(most as u64).read_to_end(&mut kept);
    let _ = io::copy(&mut stream, &mut io::sink());
    kept
}

/// What a program wrote to standard error and standard output, as one line of at most 300 UTF-16 units. A console
/// program of Windows writes in the letters of its console, so only the plain ones are sure to be right.
fn one_line(errors: &[u8], output: &[u8]) -> String {
    let text = format!("{} {}", String::from_utf8_lossy(errors), String::from_utf8_lossy(output));
    let gap = |letter: char| letter.is_whitespace() || letter.is_control();
    let words: Vec<&str> = text.split(gap).filter(|word| !word.is_empty()).collect();
    fit_units(&words.join(" "), 300)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::{BTreeMap, BTreeSet};
    use std::io::{self, Read};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    use super::*;
    use crate::fakes::{kill_handle, FakeHost};
    use crate::process::tests::helper;
    use crate::testutil::ci_factor;
    use crate::{plain_user_starter, GuardedChild, KillHandle, ProcessGuard, Spawn, StdProcessGuard};

    fn spec(kind: TaskKind, program: &str, arguments: &str) -> TaskSpec {
        TaskSpec { kind, program: program.into(), arguments: arguments.into(), user_sid: "S-1-5-21-1".into() }
    }

    fn any() -> TaskSpec {
        spec(TaskKind::App, r"C:\Program Files\lazymkv\bin\lazymkv.exe", "--elevated")
    }

    #[test]
    fn the_engine_starts_at_sign_in_and_the_app_only_when_asked() {
        let program = r"C:\Program Files\lazymkv\bin\lazymkv-engine.exe";
        let engine = task_xml(&spec(TaskKind::Engine, program, "--no-window"));
        for part in [
            "<LogonTrigger><Enabled>true</Enabled><UserId>S-1-5-21-1</UserId><Delay>PT30S</Delay></LogonTrigger>",
            "<LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel>",
            "<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>", "<Priority>7</Priority>",
            "<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>", "<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>",
            "<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>",
            "<WorkingDirectory>C:\\Program Files\\lazymkv\\bin</WorkingDirectory>"] {
            assert!(engine.contains(part), "{part}");
        }
        let app = task_xml(&spec(TaskKind::App, r"C:\Program Files\lazymkv\bin\lazymkv.exe", "--elevated"));
        assert!(!app.contains("LogonTrigger"));
        assert!(app.contains("<MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>"));
        assert!(app.contains("<Priority>5</Priority>"));
    }

    /// Whoever may start a task may also end it, so an ordinary program may start only the app's (Ruling SH-E16).
    /// Administrators own both, since an owner could change the list (Ruling SH-E15).
    #[test]
    fn an_ordinary_program_can_start_the_app_and_only_read_the_engines_task() {
        for (kind, descriptor) in [
            (TaskKind::App, "O:BAD:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;GRGX;;;S-1-5-21-1)"),
            (TaskKind::Engine, "O:BAD:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;GR;;;S-1-5-21-1)"),
        ] {
            let xml = task_xml(&TaskSpec { kind, ..any() });
            assert!(xml.contains(&format!("<SecurityDescriptor>{descriptor}</SecurityDescriptor>")), "{xml}");
        }
    }

    #[test]
    fn a_folder_with_special_letters_is_written_safely() {
        let xml = task_xml(&spec(TaskKind::App, r"C:\Zoé & <Söhne>\lazymkv.exe", "--elevated"));
        assert!(xml.contains(r"<Command>C:\Zoé &amp; &lt;Söhne&gt;\lazymkv.exe</Command>"));
    }

    /// Without these the app would end after three days, or when a laptop is unplugged.
    #[test]
    fn the_app_has_no_time_limit_and_runs_on_a_battery_too() {
        let app = task_xml(&any());
        for part in ["<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>",
            "<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>",
            "<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>",
            "<Arguments>--elevated</Arguments>", "<RunLevel>HighestAvailable</RunLevel>"] {
            assert!(app.contains(part), "{part}");
        }
    }

    #[test]
    fn everything_from_outside_is_escaped() {
        let odd = TaskSpec { user_sid: "<a>".into(), ..spec(TaskKind::Engine, r"C:\R&D\x.exe", r#"--probe "a<b&c""#) };
        let xml = task_xml(&odd);
        assert!(xml.contains(r#"<Arguments>--probe "a&lt;b&amp;c"</Arguments>"#), "{xml}");
        assert!(xml.contains(r"<WorkingDirectory>C:\R&amp;D</WorkingDirectory>"), "{xml}");
        assert_eq!(xml.matches("&lt;a&gt;").count(), 3, "the trigger, the principal and the descriptor: {xml}");
        assert!(!xml.contains("<a>"), "{xml}");
    }

    #[test]
    fn the_parts_of_a_task_follow_one_another() {
        let xml = task_xml(&any());
        let parts = [r#"<?xml version="1.0" encoding="UTF-16"?><Task "#, "<RegistrationInfo>", "<Triggers>",
            "<Principals>", "<Settings>", "<Actions ", "</Task>"];
        let places: Vec<usize> = parts.iter().map(|part| xml.find(part).unwrap_or_else(|| panic!("{part}"))).collect();
        assert_eq!(places[0], 0);
        assert!(places.is_sorted(), "{places:?}");
        assert!(xml.ends_with("</Task>"));
    }

    #[test]
    fn the_release_has_both_tasks_and_replaces_the_earlier_one() {
        let set = TaskSet::release();
        assert_eq!((set.folder.as_str(), set.earlier.as_deref()), ("lazymkv", Some("lazymkv-engine")));
        assert_eq!(set.kinds, [TaskKind::Engine, TaskKind::App]);
    }

    /// Ruling SH-R13. What follows from a refusal is not in its text: that is for the caller to add.
    #[test]
    fn a_program_that_could_be_changed_is_refused_by_the_name_of_what_could_be() {
        let program = Path::new(r"C:\Program Files\lazymkv\bin\lazymkv.exe");
        let refusal = |writable: &str| {
            let host = FakeHost::new("2026-12-27", 0);
            host.set_writable(Path::new(writable));
            refuse_changeable(program, &host)
        };
        for place in [r"C:\Program Files\lazymkv\bin\lazymkv.exe", r"C:\Program Files\lazymkv\bin",
            r"C:\Program Files\lazymkv", r"C:\Program Files"] {
            assert_eq!(refusal(place), Err(format!("an ordinary program could change {place}")));
        }
        // Not the drive's root, where Windows lets every user make a folder.
        for elsewhere in [r"C:\", "C:", r"C:\Program Files\other"] {
            assert_eq!(refusal(elsewhere), Ok(()), "{elsewhere}");
        }
    }

    /// Only of a plain path is every folder above it known, and is what Task Scheduler starts what was checked.
    #[test]
    fn a_path_that_is_not_plain_is_refused() {
        let host = FakeHost::new("2026-12-27", 0);
        for odd in [r"bin\lazymkv.exe", r"\\server\share\lazymkv.exe", r"\\?\C:\bin\lazymkv.exe", "C:lazymkv.exe", ""] {
            let error = refuse_changeable(Path::new(odd), &host).unwrap_err();
            assert_eq!(error, format!("{odd} is not a full path on a drive"));
        }
        for (odd, part) in [(r"C:\a/b\lazymkv.exe", "/"), (r"C:\%TEMP%\lazymkv.exe", "%"),
            (r"C:\$(Arg0)\lazymkv.exe", "$("), (r"C:\a$$b\lazymkv.exe", "$$")] {
            let error = refuse_changeable(Path::new(odd), &host).unwrap_err();
            assert_eq!(error, format!("{odd} holds {part}"));
        }
        for plain in [r"d:\Zoé & Co (1)\lazymkv.exe", r"C:\a$b\$c\lazymkv.exe"] {
            assert_eq!(refuse_changeable(Path::new(plain), &host), Ok(()), "{plain}");
        }
    }

    /// Stands in for schtasks.exe: the tasks that are there, every call so far, and the calls that fail.
    #[derive(Default)]
    struct Scheduler {
        tasks: BTreeSet<String>,
        calls: RefCell<Vec<String>>,
        /// A call that starts with one of these fails and changes nothing.
        refuses: Vec<&'static str>,
        /// No call gets an answer.
        silent: bool,
        /// Each call ends with this code, None for no code, and changes nothing.
        code: Option<Option<i32>>,
        /// The answer to the question for a task's XML.
        xml: Vec<u8>,
        /// Why the look at Task Scheduler itself fails, None when it answers.
        unanswered: Option<&'static str>,
    }

    impl Scheduler {
        fn with(tasks: &[&str]) -> Scheduler {
            Scheduler { tasks: tasks.iter().map(|task| task.to_string()).collect(), ..Default::default() }
        }

        fn refusing(self, refuses: &[&'static str]) -> Scheduler {
            Scheduler { refuses: refuses.to_vec(), ..self }
        }

        /// Records the call `line`. Ok says whether it is one that works.
        fn called(&self, line: &str) -> Result<bool, String> {
            self.calls.borrow_mut().push(line.to_string());
            if self.silent {
                return Err("no answer".into());
            }
            Ok(!self.refuses.iter().any(|refused| line.starts_with(refused)))
        }

        fn call(&self, arguments: &[&str]) -> Result<Ended, String> {
            let line = arguments.join(" ");
            let works = self.called(&line)?;
            if let Some(code) = self.code {
                return Ok(Ended { code, said: "ERROR: odd".into(), output: Vec::new() });
            }
            if let (true, ["/Query", "/TN", _, "/XML"]) = (works, arguments) {
                return Ok(Ended { code: Some(0), said: "<Task".into(), output: self.xml.clone() });
            }
            let done = works
                && match *arguments {
                    ["/Query" | "/Run", "/TN", name] => self.tasks.contains(name),
                    ["/Query", "/TN", _, "/XML"] => false,
                    _ => panic!("schtasks.exe does not know {line}"),
                };
            let (code, said) = if done { (0, "SUCCESS") } else { (1, "ERROR: no") };
            Ok(Ended { code: Some(code), said: said.into(), output: Vec::new() })
        }

        /// Task Scheduler's own answer, which says nothing of a task.
        fn look(&self) -> Result<(), String> {
            self.calls.borrow_mut().push("look".into());
            self.unanswered.map_or(Ok(()), |error| Err(error.to_string()))
        }
    }

    const APP: &str = r"lazymkv\app";
    const ENGINE: &str = r"lazymkv\engine";
    const EARLIER: &str = "lazymkv-engine";
    const BOTH: [&str; 2] = [APP, ENGINE];
    /// What follows the reason when a task could not be made.
    const GONE: &str = "; the task is now missing, or not to be relied on: install again, and if that fails too, \
                        remove the task by hand in Task Scheduler first";

    /// Stands in for Task Scheduler's own interface: the tasks and lazymkv's folder, and what was really changed. A
    /// removal of what is not there changes nothing.
    #[derive(Default)]
    struct Desk {
        /// The content of each task, by its full name.
        tasks: RefCell<BTreeMap<String, String>>,
        /// Whether lazymkv's folder is ours. None when it is not there.
        folder: Cell<Option<bool>>,
        changes: RefCell<Vec<String>>,
        /// The step on this name fails with this error, which begins with Windows' name of the step.
        refuses: Option<(&'static str, &'static str)>,
        /// It does so only once the task of that name was removed.
        later: bool,
        /// The folder holds something that Windows does not show, such as a task that administrators may not read.
        hides: bool,
        /// Another program makes this task as soon as it was removed.
        comes_back: Option<&'static str>,
    }

    impl Desk {
        fn with(tasks: &[&str]) -> Desk {
            let tasks = tasks.iter().map(|task| (task.to_string(), task_xml(&any()))).collect();
            Desk { tasks: RefCell::new(tasks), ..Desk::default() }
        }

        /// The folder is there as lazymkv makes it.
        fn ours(self) -> Desk {
            Desk { folder: Cell::new(Some(true)), ..self }
        }

        /// The folder is there, and an ordinary program may write to it.
        fn theirs(self) -> Desk {
            Desk { folder: Cell::new(Some(false)), ..self }
        }

        /// The earlier task is there with these arguments, written as in its XML.
        fn earlier(self, arguments: &str) -> Desk {
            let xml = task_xml(&spec(TaskKind::Engine, r"C:\tools\lazymkv-engine.exe", "HERE"));
            self.tasks.borrow_mut().insert(EARLIER.to_string(), xml.replace("HERE", arguments));
            self
        }

        fn refusing(self, name: &'static str, error: &'static str) -> Desk {
            Desk { refuses: Some((name, error)), ..self }
        }

        fn later(self) -> Desk {
            Desk { later: true, ..self }
        }

        fn hiding(self) -> Desk {
            Desk { hides: true, ..self }
        }

        /// The outcome of the step that Windows calls `step`, before anything is changed.
        fn step(&self, step: &str, name: &str) -> Result<(), String> {
            let begun = !self.later || self.changes.borrow().contains(&format!("delete {name}"));
            match self.refuses {
                Some((refused, error)) if begun && refused == name && error.starts_with(step) => Err(error.to_string()),
                _ => Ok(()),
            }
        }

        /// The task `task` by the name that it has there: Windows finds it without regard to case.
        fn known(&self, task: &str) -> Option<String> {
            self.tasks.borrow().keys().find(|name| name.eq_ignore_ascii_case(task)).cloned()
        }

        fn changed(&self, how: &str, name: &str) {
            self.changes.borrow_mut().push(format!("{how} {name}"));
        }

        fn changes(&self) -> Vec<String> {
            self.changes.borrow().clone()
        }

        fn holds(&self) -> Vec<String> {
            self.tasks.borrow().keys().filter_map(|task| Some(task.strip_prefix(r"lazymkv\")?.to_string())).collect()
        }

        fn is_empty(&self) -> bool {
            self.tasks.borrow().is_empty() && self.folder.get().is_none()
        }
    }

    impl TaskService for Desk {
        fn xml(&self, task: &str) -> Result<Option<String>, String> {
            self.step("GetTask", task)?;
            Ok(self.tasks.borrow().get(task).cloned())
        }

        fn register(&self, task: &str, xml: &str, sddl: &str) -> Result<(), String> {
            self.step("RegisterTask", task)?;
            if self.known(task).is_some() {
                return Err("RegisterTask failed with 0x800700b7".into());
            }
            // Windows would make the folder, with rights that are not ours.
            assert!(self.folder.get().is_some(), "{task} has no folder");
            let kind = if task == ENGINE { TaskKind::Engine } else { TaskKind::App };
            assert_eq!(xml, task_xml(&TaskSpec { kind, ..any() }), "{task}");
            assert_eq!(sddl, task_sddl(kind, "S-1-5-21-1"), "{task}");
            self.tasks.borrow_mut().insert(task.to_string(), xml.to_string());
            self.changed("register", task);
            Ok(())
        }

        fn delete(&self, task: &str) -> Result<(), String> {
            self.step("DeleteTask", task)?;
            if let Some(name) = self.known(task) {
                self.tasks.borrow_mut().remove(&name);
                self.changed("delete", task);
            }
            if self.comes_back == Some(task) {
                self.tasks.borrow_mut().insert(task.to_string(), "another program's".to_string());
            }
            Ok(())
        }

        fn folder(&self, name: &str) -> Result<Option<TasksFolder>, String> {
            self.step("GetFolder", name)?;
            assert_eq!(name, "lazymkv");
            // Windows promises no order.
            let holds = self.holds().into_iter().rev().collect();
            Ok(self.folder.get().map(|ours| TasksFolder { ours, holds }))
        }

        fn make_folder(&self, name: &str, sddl: &str) -> Result<(), String> {
            self.step("CreateFolder", name)?;
            assert_eq!((name, sddl), ("lazymkv", tasks_folder_sddl("S-1-5-21-1").as_str()));
            assert_eq!(self.folder.replace(Some(true)), None, "there is one of that name");
            self.changed("make", name);
            Ok(())
        }

        fn delete_folder(&self, name: &str) -> Result<bool, String> {
            self.step("DeleteFolder", name)?;
            assert_eq!(name, "lazymkv");
            assert!(self.folder.get().is_some(), "there is no folder to remove");
            if self.hides || !self.holds().is_empty() {
                return Ok(false);
            }
            self.folder.set(None);
            self.changed("delete-folder", name);
            Ok(true)
        }
    }

    /// `TaskSet::release` installed with `desk`.
    fn install(desk: &Desk) -> Result<(), String> {
        let set = TaskSet::release();
        let specs: Vec<TaskSpec> = set.kinds.iter().map(|&kind| TaskSpec { kind, ..any() }).collect();
        set.install(&specs, desk)
    }

    fn uninstall(desk: &Desk) -> Result<(), String> {
        TaskSet::release().uninstall(desk)
    }

    #[test]
    fn a_first_installation_makes_the_folder_and_then_the_tasks() {
        let desk = Desk::default();
        assert_eq!(install(&desk), Ok(()));
        assert_eq!(desk.changes(), ["make lazymkv", r"register lazymkv\app", r"register lazymkv\engine"]);
    }

    #[test]
    fn an_update_makes_each_task_anew_and_takes_the_earlier_one_last() {
        let desk = Desk::with(&[APP, ENGINE, EARLIER]).ours();
        assert_eq!(install(&desk), Ok(()));
        let expected = [r"delete lazymkv\app", r"register lazymkv\app", r"delete lazymkv\engine",
            r"register lazymkv\engine", "delete lazymkv-engine"];
        assert_eq!(desk.changes(), expected);
    }

    #[test]
    fn a_folder_of_somebody_else_is_emptied_and_made_anew() {
        let desk = Desk::with(&[APP, ENGINE]).theirs();
        assert_eq!(install(&desk), Ok(()));
        let expected = [r"delete lazymkv\app", r"delete lazymkv\engine", "delete-folder lazymkv", "make lazymkv",
            r"register lazymkv\app", r"register lazymkv\engine"];
        assert_eq!(desk.changes(), expected);
    }

    /// TS-R5.
    #[test]
    fn something_else_in_the_folder_matters_only_when_it_must_be_made_anew() {
        let not_ours = "the folder lazymkv in Task Scheduler is not lazymkv's own, and it holds something else";
        for (others, named) in [(&[r"lazymkv\backup"][..], "backup"), (&[r"lazymkv\a", r"lazymkv\b"][..], "a, b")] {
            let desk = Desk::with(&[&[APP][..], others].concat()).theirs();
            assert_eq!(install(&desk), Err(format!("{not_ours}: {named}")));
            assert_eq!(desk.changes(), [""; 0]);
            assert_eq!(install(&Desk::with(others).ours()), Ok(()));
        }

        // Windows would find it by our name too, so it is ours.
        let desk = Desk::with(&[r"lazymkv\Engine"]).theirs();
        assert_eq!(install(&desk), Ok(()));
        assert_eq!(desk.holds(), ["app", "engine"]);
    }

    /// What Windows does not show is met only when the folder is to go, and then the tasks in it have gone already.
    #[test]
    fn a_folder_with_something_that_windows_does_not_show_stays() {
        let error = "the folder lazymkv in Task Scheduler is not lazymkv's own, and it holds something that Windows \
                     does not show";
        let removed = [r"delete lazymkv\app", r"delete lazymkv\engine"];
        let desk = Desk::with(&BOTH).theirs().hiding();
        assert_eq!(install(&desk), Err(format!(r"{error}; now missing: lazymkv\app, lazymkv\engine")));
        assert_eq!(desk.changes(), removed);
        assert_eq!(install(&Desk::default().theirs().hiding()), Err(error.to_string()));
        assert_eq!(install(&Desk::with(&BOTH).ours().hiding()), Ok(()));

        let desk = Desk::with(&BOTH).ours().hiding();
        assert_eq!(uninstall(&desk), Ok(()), "TS-R6");
        assert_eq!(desk.changes(), removed);
    }

    #[test]
    fn an_earlier_task_with_a_data_folder_stops_it_before_anything_changes() {
        let cases = [("--no-window", false), ("", false), (r"--no-window --data D:\x", true),
            (r#"&quot;--data&quot; &quot;D:\a &amp; b&quot;"#, true)];
        for (arguments, refused) in cases {
            let desk = Desk::with(&[APP]).ours().earlier(arguments);
            let expected = if refused { Err(DATA_OF_ITS_OWN.to_string()) } else { Ok(()) };
            assert_eq!(install(&desk), expected, "{arguments}");
            assert_eq!(desk.changes().is_empty(), refused, "{arguments}");
        }
    }

    /// With the task its data folder would be forgotten, so what was not read counts.
    #[test]
    fn an_earlier_task_that_is_not_read_to_its_end_stops_it_before_anything_changes() {
        let whole = Desk::default().earlier("--no-window").tasks.take().remove(EARLIER).unwrap();
        let cut = |at: &str| whole.split_once(at).unwrap().0.to_string();
        for xml in [cut("<Actions"), cut("window</Arguments>"), cut("</Task>"), whole.replace("<Exec>", "<Exec><!--"),
            whole.replace("</Command>", "</Program>"), String::new()] {
            let desk = Desk::with(&[APP]).ours();
            desk.tasks.borrow_mut().insert(EARLIER.to_string(), xml.clone());
            let error = "the task lazymkv-engine could not be read to its end";
            assert_eq!(install(&desk), Err(error.to_string()), "{xml}");
            assert_eq!(desk.changes(), [""; 0], "{xml}");
        }
    }

    /// The user of a task is the one that it runs as, not the one of its trigger. A name is looked up. When Windows
    /// can't tell whose it is, it stays, unless it is that of this program's own account.
    #[test]
    fn the_tasks_that_are_there_come_with_their_users() {
        let sid_of = |name: &str| match name {
            r"PC\Ada" => Ok(Some("S-1-5-21-7".to_string())),
            r"PC\gone" => Ok(None),
            r"AWAY\Zoé & Co" | r"away\JÜRGEN" | "Jürgen" => Err(1789),
            other => panic!("{other} is looked up"),
        };
        let own = || Some(("S-1-5-21-9".to_string(), r"AWAY\Jürgen".to_string()));
        let there = |desk: &Desk| TaskSet::release().there(desk, &sid_of, &own);
        let task = |name: &str, user: Option<&str>, other_data_folder: bool| TaskThere {
            name: name.to_string(),
            user_sid: user.map(str::to_string),
            other_data_folder,
        };
        assert_eq!(there(&Desk::default()), Ok(Vec::new()));

        let number = Some("S-1-5-21-1");
        let desk = Desk::with(&BOTH).earlier("--no-window");
        assert_eq!(there(&desk), Ok(vec![task(ENGINE, number, false), task(APP, number, false),
            task(EARLIER, number, false)]));
        let desk = Desk::default().earlier(r"--no-window --data D:\x");
        assert_eq!(there(&desk), Ok(vec![task(EARLIER, number, true)]));

        let principal = |user: &str| format!("<Principal id=\"Author\">{user}<LogonType>");
        let usual = task_xml(&spec(TaskKind::Engine, "x", ""));
        assert!(usual.contains(&principal("<UserId>S-1-5-21-1</UserId>")));
        for (written, user) in [
            (r"<UserId>PC\Ada</UserId>", Some("S-1-5-21-7")),
            (r"<UserId>PC\gone</UserId>", None),
            (r"<UserId>AWAY\Zoé &amp; Co</UserId>", Some(r"AWAY\Zoé & Co")),
            (r"<UserId>away\JÜRGEN</UserId>", Some("S-1-5-21-9")),
            // The account of that name on this PC would be another one.
            ("<UserId>Jürgen</UserId>", Some("Jürgen")),
            ("<GroupId>S-1-5-32-545</GroupId>", None),
        ] {
            let desk = Desk::default();
            let xml = usual.replace(&principal("<UserId>S-1-5-21-1</UserId>"), &principal(written));
            desk.tasks.borrow_mut().insert(ENGINE.to_string(), xml);
            assert_eq!(there(&desk), Ok(vec![task(ENGINE, user, false)]), "{written}");
        }
    }

    /// It judges the earlier task as an installation does.
    #[test]
    fn a_task_that_is_not_read_whole_makes_the_tasks_unknown() {
        let there = |desk: &Desk| TaskSet::release().there(desk, &|_| Ok(None), &|| None);
        // Windows' own answer for a task whose rights leave out administrators.
        let error = "GetTask failed with 0x80070005";
        for name in [ENGINE, APP, EARLIER] {
            assert_eq!(there(&Desk::with(&BOTH).refusing(name, error)), Err(error.to_string()));
            let desk = Desk::with(&[name]);
            desk.tasks.borrow_mut().get_mut(name).unwrap().truncate(900);
            assert_eq!(there(&desk), Err(format!("the task {name} could not be read to its end")));
        }
        // What was read of it says enough.
        let desk = Desk::default().earlier(r"--data D:\x");
        desk.tasks.borrow_mut().get_mut(EARLIER).unwrap().push('<');
        assert_eq!(install(&desk), Err(DATA_OF_ITS_OWN.to_string()));
        assert!(there(&desk).is_ok_and(|tasks| tasks[0].other_data_folder));
    }

    /// TS-R7: the engine takes a shorter word and a value after `=` too (`lazymkv_dev::Args`).
    #[test]
    fn a_data_folder_counts_however_it_is_written() {
        for arguments in [r"--data D:\x", r"--data=D:\x", r#""--data" "D:\a b""#, r#""--data=D:\a b" --no-window"#,
            r#"--"data" x"#, "--dat x", "--d=x", "--no-window\t--data x", "--data"] {
            assert!(other_data_folder(arguments), "{arguments}");
        }
        for arguments in ["", "--no-window", "--", "- x", "data", "--database x", r"--no-window D:\--data"] {
            assert!(!other_data_folder(arguments), "{arguments}");
        }
    }

    /// Whatever is left of an installation, the next one and the removal go through.
    #[test]
    fn half_an_installation_is_finished_or_removed() {
        for there in [&[][..], &[APP], &[ENGINE], &[EARLIER], &[APP, EARLIER], &[ENGINE, EARLIER]] {
            assert_eq!(install(&Desk::with(there).ours()), Ok(()), "{there:?}");
            let desk = Desk::with(there).ours();
            assert_eq!(uninstall(&desk), Ok(()), "{there:?}");
            assert!(desk.is_empty(), "{there:?}");
        }
        assert_eq!(uninstall(&Desk::default()), Ok(()));
    }

    /// TS-R6.
    #[test]
    fn a_removal_leaves_the_engines_task_for_last() {
        let desk = Desk::with(&[APP, ENGINE, EARLIER]).ours();
        assert_eq!(uninstall(&desk), Ok(()));
        let expected =
            [r"delete lazymkv\app", "delete lazymkv-engine", r"delete lazymkv\engine", "delete-folder lazymkv"];
        assert_eq!(desk.changes(), expected);

        let stuck = Desk::with(&[APP, ENGINE, EARLIER]).ours().refusing(EARLIER, "DeleteTask failed with 0x80070005");
        let error = uninstall(&stuck).unwrap_err();
        let expected =
            "Windows does not let lazymkv remove the task lazymkv-engine. (DeleteTask failed with 0x80070005)";
        assert_eq!(error, expected);
        assert_eq!(stuck.changes(), [r"delete lazymkv\app"]);

        let shared = Desk::with(&[APP, ENGINE, r"lazymkv\backup"]).ours();
        assert_eq!(uninstall(&shared), Ok(()));
        assert_eq!(shared.changes(), [r"delete lazymkv\app", r"delete lazymkv\engine"]);
    }

    /// The step that fails is the last one, so in a folder of ours the engine's task is only touched once the app's is
    /// made, and the earlier task only once the engine's is. Both looks come before every change (TS-R3). Our tasks
    /// that went with a folder that was not ours are named as long as they are missing.
    #[test]
    fn a_step_that_fails_is_named_and_nothing_follows_it() {
        let stuck =
            |task: &str, detail: &str| format!("Windows does not let lazymkv remove the task {task}. ({detail})");
        let making = |task: &str, detail: &str| format!("registering the task {task}: {detail}{GONE}");
        let folder = |what: &str| format!("the folder lazymkv in Task Scheduler could not be {what}");
        // The first is Windows' answer for a task that leaves out administrators (TS-R8).
        let (get_task, delete) = ("GetTask failed with 0x80070005", "DeleteTask failed with 0x80070005");
        let (register, get_folder) = ("RegisterTask failed with 0x80070005", "GetFolder failed with 0x80070005");
        let (make, delete_folder) = ("CreateFolder failed with 0x800700b7", "DeleteFolder failed with 0x80070005");
        let missing = |error: String, tasks: &str| format!("{error}; now missing: {tasks}");
        let both = r"lazymkv\app, lazymkv\engine";

        let first = Desk::default;
        let update = || Desk::with(&[APP, ENGINE, EARLIER]).ours();
        let anew = || Desk::with(&[APP, ENGINE, EARLIER]).theirs();
        let anew_with = |tasks: &[&str]| Desk::with(tasks).theirs();
        // The last number says how many of its changes such an installation made before the step.
        for (desk, name, refusal, error, made) in [
            (first(), "lazymkv", make, format!("{}: {make}", folder("made")), 0),
            (update(), EARLIER, get_task, stuck(EARLIER, get_task), 0),
            (update(), "lazymkv", get_folder, format!("{}: {get_folder}", folder("looked at")), 0),
            (update(), APP, delete, stuck(APP, delete), 0),
            (update(), APP, register, making(APP, register), 1),
            (update(), ENGINE, delete, stuck(ENGINE, delete), 2),
            (update(), ENGINE, register, making(ENGINE, register), 3),
            (update(), EARLIER, delete, stuck(EARLIER, delete), 4),
            (anew(), APP, delete, stuck(APP, delete), 0),
            (anew(), ENGINE, delete, missing(stuck(ENGINE, delete), APP), 1),
            (anew(), "lazymkv", delete_folder, missing(format!("{}: {delete_folder}", folder("removed")), both), 2),
            (anew(), "lazymkv", make, missing(format!("{}: {make}", folder("made")), both), 3),
            (anew().later(), APP, delete, missing(stuck(APP, delete), both), 4),
            (anew(), APP, register, missing(making(APP, register), ENGINE), 4),
            (anew().later(), ENGINE, delete, missing(stuck(ENGINE, delete), ENGINE), 5),
            (anew(), ENGINE, register, making(ENGINE, register), 5),
            (anew(), EARLIER, delete, stuck(EARLIER, delete), 6),
            // Only what was there is missing.
            (anew_with(&[APP]), "lazymkv", make, missing(format!("{}: {make}", folder("made")), APP), 2),
            (anew_with(&[r"lazymkv\Engine"]), APP, register, missing(making(APP, register), ENGINE), 3),
            (anew_with(&[EARLIER]), "lazymkv", delete_folder, format!("{}: {delete_folder}", folder("removed")), 0),
            (anew_with(&[EARLIER]), "lazymkv", make, format!("{}: {make}", folder("made")), 1),
            (anew_with(&[EARLIER]), APP, register, making(APP, register), 2),
        ] {
            let whole = Desk { tasks: desk.tasks.clone(), folder: desk.folder.clone(), ..Desk::default() };
            assert_eq!(install(&whole), Ok(()));
            let desk = desk.refusing(name, refusal);
            assert_eq!(install(&desk), Err(error), "{name}: {refusal}");
            assert_eq!(desk.changes(), whole.changes()[..made], "{name}: {refusal}");
        }

        for (what, refusal) in [("looked at", get_folder), ("removed", delete_folder)] {
            let error = format!("{}: {refusal}; its tasks are removed", folder(what));
            assert_eq!(uninstall(&update().refusing("lazymkv", refusal)), Err(error));
        }
    }

    /// Without an earlier task no task starts an engine then. The next installation makes it.
    #[test]
    fn an_engine_task_that_could_not_be_made_anew_comes_back_with_the_next_installation() {
        let desk = Desk::with(&BOTH).ours().refusing(ENGINE, "RegisterTask failed with 0x80070005");
        assert!(install(&desk).is_err());
        assert_eq!(desk.holds(), ["app"]);
        let desk = Desk { refuses: None, ..desk };
        assert_eq!(install(&desk), Ok(()));
        assert_eq!(desk.holds(), ["app", "engine"]);
    }

    /// Ruling SH-E23: it has another owner, who could change it. There is no second try.
    #[test]
    fn a_task_that_another_program_puts_in_between_is_not_taken_over() {
        let desk = Desk { comes_back: Some(APP), ..Desk::with(&BOTH).ours() };
        let error = format!(r"registering the task lazymkv\app: RegisterTask failed with 0x800700b7{GONE}");
        assert_eq!(install(&desk), Err(error));
        assert_eq!(desk.changes(), [r"delete lazymkv\app"]);
    }

    #[test]
    fn a_missing_task_is_told_from_one_that_does_not_start() {
        let set = TaskSet::release();
        let start = |scheduler: &Scheduler| set.start(TaskKind::App, &|arguments| scheduler.call(arguments));
        assert_eq!(start(&Scheduler::with(&BOTH)), Ok(()));
        assert_eq!(start(&Scheduler::with(&[BOTH[1]])), Err(RunError::Missing));
        let refused = r"the task lazymkv\app could not be started: schtasks.exe ended with code 1: ERROR: no";
        assert_eq!(start(&Scheduler::with(&BOTH).refusing(&["/Run"])), Err(RunError::Failed(refused.into())));
    }

    /// SP-R4: on a PC with only the older task, "Start lazymkv" runs that one. It starts no app.
    #[test]
    fn the_earlier_task_is_started_when_the_new_one_is_not_there() {
        let set = TaskSet::release();
        let start = |scheduler: &Scheduler, kind| set.start(kind, &|arguments| scheduler.call(arguments));
        let ran = |scheduler: &Scheduler| {
            let calls = scheduler.calls.borrow();
            calls.iter().filter(|call| call.starts_with("/Run")).cloned().collect::<Vec<_>>()
        };

        let older = Scheduler::with(&[EARLIER]);
        assert_eq!(start(&older, TaskKind::Engine), Ok(()));
        assert_eq!(ran(&older), ["/Run /TN lazymkv-engine"]);
        assert_eq!(start(&older, TaskKind::App), Err(RunError::Missing));
        assert_eq!(ran(&older), ["/Run /TN lazymkv-engine"], "nothing was run for the app");

        let both = Scheduler::with(&[EARLIER, BOTH[1]]);
        assert_eq!(start(&both, TaskKind::Engine), Ok(()));
        assert_eq!(ran(&both), [r"/Run /TN lazymkv\engine"]);
    }

    /// A schtasks.exe that gives no answer does not say that a task is missing.
    #[test]
    fn no_answer_is_a_failure() {
        let silent = Scheduler { silent: true, ..Scheduler::with(&BOTH) };
        let set = TaskSet::release();
        assert!(matches!(set.start(TaskKind::App, &|arguments| silent.call(arguments)), Err(RunError::Failed(_))));
    }

    fn task_is_off(xml: &str) -> bool {
        Switches::of(xml).off()
    }

    /// The XML of the task `kind` as we make it, with `from` replaced by `to`.
    fn changed(kind: TaskKind, from: &str, to: &str) -> String {
        let xml = task_xml(&TaskSpec { kind, ..any() });
        assert!(xml.contains(from), "{xml}");
        xml.replacen(from, to, 1)
    }

    const TRIGGER_ON: &str = "<LogonTrigger><Enabled>true</Enabled>";
    const TRIGGER_OFF: &str = "<LogonTrigger><Enabled>false</Enabled>";

    #[test]
    fn a_task_is_off_when_it_or_its_trigger_is_off() {
        for kind in [TaskKind::Engine, TaskKind::App] {
            assert!(!task_is_off(&task_xml(&TaskSpec { kind, ..any() })), "{kind:?}, as we make it");
            for off in ["false", "0", "\r\n  false\r\n"] {
                assert!(task_is_off(&changed(kind, "<Settings>", &format!("<Settings><Enabled>{off}</Enabled>"))));
            }
        }
        assert!(task_is_off(&changed(TaskKind::Engine, TRIGGER_ON, TRIGGER_OFF)));
        assert!(task_is_off("<Settings><Enabled>false</Enabled></Settings>"));
        assert!(task_is_off("<LogonTrigger>\r\n <Enabled> false </Enabled>"));
        assert!(!task_is_off("<Settings><Enabled>true</Enabled></Settings>"));
    }

    #[test]
    fn a_task_with_several_triggers_is_off_only_when_all_are() {
        let with = |triggers: &str| {
            changed(TaskKind::App, "<Triggers></Triggers>", &format!("<Triggers>\r\n  {triggers}\r\n</Triggers>"))
        };
        let on = "<TimeTrigger><Enabled>true</Enabled></TimeTrigger>";
        let off = "<BootTrigger><Enabled>0</Enabled></BootTrigger>";
        for (triggers, is_off) in [
            (off.to_string(), true),
            (format!("{off}{off}"), true),
            (format!("{off}{on}"), false),
            (format!("{on}{off}"), false),
            // A trigger that says nothing of it is on.
            (format!("{off}<LogonTrigger />"), false),
            (format!("{off}<LogonTrigger><Delay>PT30S</Delay></LogonTrigger>"), false),
        ] {
            assert_eq!(task_is_off(&with(&triggers)), is_off, "{triggers}");
        }
    }

    /// Only two places of a task say whether it is off, whatever stands in its other parts.
    #[test]
    fn a_word_in_another_place_switches_nothing_off() {
        const OFF: &str = "<Enabled>false</Enabled>";
        for (from, to) in [
            ("<RegistrationInfo>", format!("<RegistrationInfo><Description>{}</Description>", xml_text(OFF))),
            ("<RegistrationInfo>", format!("<RegistrationInfo><Description><![CDATA[{OFF}]]></Description>")),
            ("<RegistrationInfo>", format!("<RegistrationInfo><Data><Settings>{OFF}</Settings></Data>")),
            ("<RegistrationInfo>", format!("<RegistrationInfo><Data><LogonTrigger>{OFF}</LogonTrigger></Data>")),
            ("<Settings>", format!("<!-- <Settings>{OFF}</Settings> --><Settings>")),
            ("<Settings>", format!("<Settings><IdleSettings>{OFF}</IdleSettings>")),
            ("<Settings>", format!("<Settings a='{OFF}' b=\"'>\">")),
            (TRIGGER_ON, format!("<LogonTrigger><Repetition>{OFF}</Repetition><Enabled>true</Enabled>")),
        ] {
            let xml = changed(TaskKind::Engine, from, &to);
            assert!(!task_is_off(&xml) && Switches::of(&xml).whole, "{to}");
        }
    }

    #[test]
    fn the_text_of_an_element_is_read_from_its_own_place() {
        let xml = task_xml(&spec(TaskKind::Engine, r"C:\R&D\lazymkv-engine.exe", r#"--probe "a<b&c>&lt;""#));
        let arguments = |xml: &str| text_of(xml, "Exec", "Arguments");
        assert_eq!(arguments(&xml).as_deref(), Some(r#"--probe "a<b&c>&lt;""#));
        assert_eq!(text_of(&xml, "Exec", "WorkingDirectory").as_deref(), Some(r"C:\R&D"));
        assert_eq!(text_of(&xml, "Principal", "UserId").as_deref(), Some("S-1-5-21-1"));

        let own = r#"<Arguments>--probe "a&lt;b&amp;c&gt;&amp;lt;"</Arguments>"#;
        assert!(xml.contains(own), "{xml}");
        for (written, read) in [
            ("<Arguments>&quot;Zoé&apos;s&quot; &amp;amp;</Arguments>", Some(r#""Zoé's" &amp;"#)),
            ("<Arguments></Arguments>", Some("")),
            ("<Arguments />", Some("")),
            ("", None),
            ("<Arguments>one</Arguments></Exec><Exec><Arguments>two</Arguments>", Some("one")),
        ] {
            assert_eq!(arguments(&xml.replace(own, written)).as_deref(), read, "{written}");
        }
        // The trigger names a user too.
        let without = xml.replace("<UserId>S-1-5-21-1</UserId><LogonType>", "<LogonType>");
        assert_ne!(without, xml);
        assert_eq!(text_of(&without, "Principal", "UserId"), None);
    }

    /// `kind` as `scheduler` has it.
    fn state(scheduler: &Scheduler, kind: TaskKind) -> Result<TaskState, String> {
        TaskSet::release().state(kind, &|arguments| scheduler.call(arguments), &|| scheduler.look())
    }

    /// A scheduler with `tasks`, each of which has the XML `xml`.
    fn holding(tasks: &[&str], xml: &[u8]) -> Scheduler {
        Scheduler { xml: xml.to_vec(), ..Scheduler::with(tasks) }
    }

    #[test]
    fn a_task_is_looked_up_by_its_own_name() {
        let engine = task_xml(&TaskSpec { kind: TaskKind::Engine, ..any() });
        let own = r"/Query /TN lazymkv\engine";
        let calls = |scheduler: &Scheduler| scheduler.calls.borrow().clone();

        let both = holding(&[EARLIER, BOTH[1]], engine.as_bytes());
        assert_eq!(state(&both, TaskKind::Engine), Ok(TaskState::Ready));
        assert_eq!(calls(&both), [own.to_string(), format!("{own} /XML")]);

        let none = Scheduler::default();
        assert_eq!(state(&none, TaskKind::Engine), Ok(TaskState::Missing));
        assert_eq!(calls(&none), [own, "look"], "one look, and only after the name");
    }

    /// IN-R25: with only the older task there, the engine's task is missing, and a start still runs the older one
    /// (SP-R4).
    #[test]
    fn the_earlier_task_does_not_count_and_is_still_started() {
        let older = holding(&[EARLIER], task_xml(&TaskSpec { kind: TaskKind::Engine, ..any() }).as_bytes());
        assert_eq!(state(&older, TaskKind::Engine), Ok(TaskState::Missing));
        assert_eq!(state(&older, TaskKind::App), Ok(TaskState::Missing));
        assert!(!older.calls.borrow().iter().any(|call| call.contains(EARLIER)), "the older task was asked for");
        let started = TaskSet::release().start(TaskKind::Engine, &|arguments| older.call(arguments));
        assert_eq!(started, Ok(()));
        assert_eq!(older.calls.borrow().last().map(String::as_str), Some("/Run /TN lazymkv-engine"));
    }

    /// The app's task has no trigger, since it starts only when asked. The engine's would never start by itself so.
    #[test]
    fn a_task_that_does_not_start_by_itself_is_off() {
        let xml = |kind, from: &str, to: &str| changed(kind, from, to).into_bytes();
        let switched_off = "<Settings><Enabled>false</Enabled>";
        let engines = [
            (xml(TaskKind::Engine, "<Settings>", switched_off), TaskState::Off),
            (xml(TaskKind::Engine, TRIGGER_ON, TRIGGER_OFF), TaskState::Off),
            (xml(TaskKind::App, "<Triggers></Triggers>", "<Triggers />"), TaskState::Off),
            (xml(TaskKind::App, "<Triggers></Triggers>", ""), TaskState::Off),
        ];
        for (xml, expected) in engines {
            let shown = String::from_utf8_lossy(&xml);
            assert_eq!(state(&holding(&BOTH, &xml), TaskKind::Engine), Ok(expected), "{shown}");
        }
        let app = task_xml(&any()).into_bytes();
        assert_eq!(state(&holding(&BOTH, &app), TaskKind::App), Ok(TaskState::Ready));
        let app = xml(TaskKind::App, "<Settings>", switched_off);
        assert_eq!(state(&holding(&BOTH, &app), TaskKind::App), Ok(TaskState::Off));
    }

    /// The XML names UTF-16 in its first line whatever it is written in.
    #[test]
    fn the_xml_is_read_in_the_consoles_letters_and_in_utf_16() {
        let folder = r"C:\Zoé & Co\lazymkv-engine.exe";
        let on = task_xml(&spec(TaskKind::Engine, folder, "--no-window")).replace("><", ">\r\n  <");
        let off = on.replace("<Enabled>true</Enabled>", "<Enabled>false</Enabled>");
        for (xml, expected) in [(&on, TaskState::Ready), (&off, TaskState::Off)] {
            // One byte for each letter, as an older console has it.
            let console: Vec<u8> = xml.chars().map(|letter| u8::try_from(letter).unwrap()).collect();
            let units = || std::iter::once(0xFEFF).chain(xml.encode_utf16());
            let little: Vec<u8> = units().flat_map(u16::to_le_bytes).collect();
            let big: Vec<u8> = units().flat_map(u16::to_be_bytes).collect();
            for written in [console, xml.clone().into_bytes(), little, big] {
                assert_eq!(state(&holding(&BOTH, &written), TaskKind::Engine), Ok(expected), "{:?}", &written[..8]);
            }
        }
    }

    /// Ready is only what was read whole.
    #[test]
    fn an_xml_that_cannot_be_read_is_a_failure() {
        let whole = task_xml(&TaskSpec { kind: TaskKind::Engine, ..any() });
        let cut = |end: &str| whole.split_once(end).unwrap().0.to_string();
        for odd in [String::new(), "no XML".into(), cut("</Task>"), cut("</Settings>"), cut("<Settings>"), cut("Task>"),
            whole.replace("</Triggers>", "</Trigger>"), whole.replace("Task", "Job"), format!("{whole}<Task>"),
            format!("{whole}</Task>"), format!("<!--{whole}")] {
            let error = state(&holding(&BOTH, odd.as_bytes()), TaskKind::Engine).unwrap_err();
            assert_eq!(error, r"the task lazymkv\engine could not be read: its XML is not whole", "{odd}");
        }

        let mut long = whole.clone().into_bytes();
        long.resize(MOST_XML, b' ');
        assert_eq!(state(&holding(&BOTH, &long), TaskKind::Engine), Ok(TaskState::Ready));
        long.push(b' ');
        let error = state(&holding(&BOTH, &long), TaskKind::Engine).unwrap_err();
        assert_eq!(error, r"the task lazymkv\engine could not be read: its XML is longer than 65536 bytes");
    }

    /// Neither the task's switch nor a trigger's counts as on when it says something else.
    #[test]
    fn a_switch_that_is_neither_on_nor_off_is_a_failure() {
        let engine = |from: &str, to: &str| {
            state(&holding(&BOTH, changed(TaskKind::Engine, from, to).as_bytes()), TaskKind::Engine)
        };
        let error = r"the task lazymkv\engine could not be read: a switch in its XML is neither on nor off";
        for odd in ["<Enabled>maybe</Enabled>", "<Enabled>False</Enabled>", "<Enabled></Enabled>", "<Enabled />",
            "<Enabled><![CDATA[false]]></Enabled>"] {
            assert_eq!(engine("<Settings>", &format!("<Settings>{odd}")), Err(error.to_string()), "{odd}");
            assert_eq!(engine(TRIGGER_ON, &format!("<LogonTrigger>{odd}")), Err(error.to_string()), "{odd}");
            let elsewhere = format!("<Settings><IdleSettings>{odd}</IdleSettings>");
            assert_eq!(engine("<Settings>", &elsewhere), Ok(TaskState::Ready), "{elsewhere}");
        }
        for on in ["true", "1", " true "] {
            assert_eq!(engine("<Settings>", &format!("<Settings><Enabled>{on}</Enabled>")), Ok(TaskState::Ready));
        }
    }

    /// schtasks.exe ends with 1 when it knows no such task, and may do so too when Task Scheduler does not answer. So a
    /// task is missing only when Task Scheduler itself answered after that.
    #[test]
    fn an_error_is_never_a_missing_task() {
        let silent = Scheduler { silent: true, ..Scheduler::with(&BOTH) };
        let error = state(&silent, TaskKind::Engine).unwrap_err();
        assert_eq!(error, r"the task lazymkv\engine was not looked up: no answer");

        for (code, how) in [
            (Some(-1_073_741_502), "with code -1073741502"),
            (Some(2), "with code 2"),
            (None, "without a code"),
        ] {
            let odd = Scheduler { code: Some(code), ..Scheduler::default() };
            let error = state(&odd, TaskKind::Engine).unwrap_err();
            let expected = format!(r"the task lazymkv\engine was not looked up: schtasks.exe ended {how}: ERROR: odd");
            assert_eq!(error, expected);
        }

        for (kind, name) in [(TaskKind::Engine, "engine"), (TaskKind::App, "app")] {
            let away = Scheduler { code: Some(Some(1)), unanswered: Some("Connect failed"), ..Scheduler::default() };
            let expected = format!(r"it is not known whether the task lazymkv\{name} is there: Connect failed");
            assert_eq!(state(&away, kind), Err(expected));
        }

        let unreadable = Scheduler::with(&BOTH).refusing(&[r"/Query /TN lazymkv\engine /XML"]);
        let error = state(&unreadable, TaskKind::Engine).unwrap_err();
        assert_eq!(error, r"the task lazymkv\engine could not be read: schtasks.exe ended with code 1: ERROR: no");
    }

    /// schtasks.exe did find it, so Task Scheduler answers.
    #[test]
    fn task_scheduler_itself_is_not_asked_about_a_task_that_was_found() {
        let engine = task_xml(&TaskSpec { kind: TaskKind::Engine, ..any() });
        let found = Scheduler { unanswered: Some("Connect failed"), ..holding(&[BOTH[1]], engine.as_bytes()) };
        assert_eq!(state(&found, TaskKind::Engine), Ok(TaskState::Ready));
        assert!(!found.calls.borrow().contains(&"look".to_string()));
    }

    #[test]
    fn a_failed_step_has_its_name_and_the_code_as_windows_writes_it() {
        assert_eq!(step_failed("RegisterTask", 0x8004_131A_u32 as i32), "RegisterTask failed with 0x8004131a");
        assert_eq!(step_failed("RegisterTask", 0x0004_131B), "RegisterTask failed with 0x0004131b");
    }

    /// Every other code leaves open whether the thing is there (TS-R2).
    #[test]
    fn only_two_codes_say_that_something_is_not_there() {
        for code in [0x8007_0002_u32, 0x8007_0003] {
            assert!(is_not_there(code as i32), "{code:#010x}");
        }
        for code in [0, 1, 2, 3, 0x8007_0005, 0x8007_00b7, 0x8004_1315, 0x8003_0002, u32::MAX] {
            assert!(!is_not_there(code as i32), "{code:#010x}");
        }
    }

    /// The call may still end later, so what it was to do may be done or not.
    #[test]
    fn a_call_without_an_answer_is_neither_done_nor_failed() {
        assert_eq!(answer_within(limit(), || Ok(())), Ok(()));
        assert_eq!(answer_within(limit(), || Ok(Some("its answer"))), Ok(Some("its answer")));
        assert_eq!(answer_within(limit(), || Err::<(), _>("refused".into())), Err("refused".to_string()));
        let (_held, never) = std::sync::mpsc::channel::<()>();
        let error = answer_within(Duration::from_millis(100), move || never.recv().map_err(|error| error.to_string()));
        let expected = "Task Scheduler did not answer within 0.1 s, so it is not known what came of it";
        assert_eq!(error, Err(expected.to_string()));
    }

    /// The longest wait for something that must happen.
    fn limit() -> Duration {
        Duration::from_secs(30) * ci_factor()
    }

    #[test]
    fn a_program_that_writes_a_lot_is_read_to_its_end() {
        let ended = run_to_end(&StdProcessGuard, &helper("flood"), limit()).unwrap();
        assert_eq!(ended.code, Some(0));
        assert!(ended.said.starts_with("eeee") && ended.said.ends_with('…'), "{}", ended.said);
        assert_eq!(ended.said.encode_utf16().count(), 300);
        // The test program's own first lines come before the 300,000 letters.
        assert!(ended.output.len() == MOST_OUTPUT && ended.output.ends_with(b"oooo"), "{} bytes", ended.output.len());
    }

    #[test]
    fn a_failure_gives_its_code_and_what_was_said() {
        let spawn = Spawn { args: vec!["--no-such-option".into()], ..helper("echo") };
        let ended = run_to_end(&StdProcessGuard, &spawn, limit()).unwrap();
        assert_ne!(ended.code, Some(0));
        assert!(ended.said.contains("no-such-option"), "{}", ended.said);
        let absent = Spawn { program: PathBuf::from("lazymkv-no-such-program"), ..Spawn::default() };
        let error = run_to_end(&StdProcessGuard, &absent, limit()).unwrap_err();
        assert!(error.starts_with("lazymkv-no-such-program could not be started: "), "{error}");
    }

    #[test]
    fn what_was_said_becomes_one_short_line_whatever_the_letters() {
        assert_eq!(one_line(b"ERROR: \x82t\x82 \r\n\r\n", b"\0 more\t text \n"), "ERROR: \u{fffd}t\u{fffd} more text");
        assert_eq!(one_line(b"", b""), "");
    }

    /// A child that ends only when it is killed.
    struct Stuck(Arc<AtomicBool>);

    impl ProcessGuard for Stuck {
        fn spawn(&self, _: &Spawn) -> io::Result<Box<dyn GuardedChild>> {
            Ok(Box::new(Stuck(Arc::clone(&self.0))))
        }
    }

    impl GuardedChild for Stuck {
        fn take_stdout(&mut self) -> Box<dyn Read + Send> {
            Box::new(io::empty())
        }

        fn take_stderr(&mut self) -> Box<dyn Read + Send> {
            Box::new(io::empty())
        }

        fn killer(&self) -> KillHandle {
            let killed = Arc::clone(&self.0);
            kill_handle(move || {
                killed.store(true, Ordering::SeqCst);
                Ok(())
            })
        }

        fn wait(&mut self) -> io::Result<Option<i32>> {
            while !self.0.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(Some(1))
        }
    }

    #[test]
    fn a_program_that_does_not_end_is_ended() {
        let killed = Arc::new(AtomicBool::new(false));
        let spawn = Spawn { program: PathBuf::from("stuck.exe"), ..Spawn::default() };
        let error = run_to_end(&Stuck(Arc::clone(&killed)), &spawn, Duration::from_millis(100)).unwrap_err();
        assert_eq!(error, "stuck.exe did not answer within 0.1 s and was ended");
        assert!(killed.load(Ordering::SeqCst));
    }

    /// `spawn` for a start as the user.
    fn as_user(spawn: Spawn) -> UserSpawn {
        UserSpawn { program: spawn.program, args: spawn.args, env: spawn.env, cwd: std::env::temp_dir() }
    }

    #[test]
    fn a_program_of_the_user_gives_its_code_or_is_ended() {
        let starter = plain_user_starter(Arc::new(StdProcessGuard));
        assert_eq!(run_as_user(&*starter, &as_user(helper("nothing")), limit()), Ok(Some(0)));
        let wrong = Spawn { args: vec!["--no-such-option".into()], ..helper("nothing") };
        let code = run_as_user(&*starter, &as_user(wrong), limit()).unwrap();
        assert!(code.is_some_and(|code| code != 0), "{code:?}");
        let absent = Spawn { program: PathBuf::from("lazymkv-no-such-program"), ..Spawn::default() };
        let error = run_as_user(&*starter, &as_user(absent), limit()).unwrap_err();
        assert!(error.starts_with("the start failed: "), "{error}");
        let killed = Arc::new(AtomicBool::new(false));
        let stuck = plain_user_starter(Arc::new(Stuck(Arc::clone(&killed))));
        assert_eq!(run_as_user(&*stuck, &as_user(Spawn::default()), Duration::from_millis(100)), Ok(None));
        assert!(killed.load(Ordering::SeqCst));
    }
}
