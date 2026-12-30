//! Task Scheduler's own interface, as far as lazymkv needs it: to make, read and remove a task, to ask for an answer
//! (the desktop app's design, part 7.1; Rulings SH-E18 and SH-E23), and to look at, make and remove a folder (the
//! installer's design, part 6.5; Rulings TS-R1 and TS-R2). Unlike schtasks.exe it says by a code of its own that
//! something is not there, and its `RegisterTask` can be told to refuse a name that is taken and to add nothing to the
//! access list, and takes the XML without a file. windows-sys has no COM interfaces, so the tables of those that are
//! needed stand here, as in Microsoft's taskschd.h.
//!
//! The functions start COM for their thread, which may not have been set up for COM in another way, and have no limit
//! of their own. So they are called on a thread of their own with a limit, which `Service` and `SchTasks` do
//! (`tasks::answer_within`). Task Scheduler takes the rights of the thread that connects to it. A process with raised
//! rights gets the class from the machine's registration only, never from the user's, which any program of the user can
//! change: "The COM Elevation Moniker" says it of a process raised by User Account Control, and "Merged View of
//! HKEY_CLASSES_ROOT" of one with User Account Control off. Every Err names the step and its HRESULT.

use std::ffi::c_void;
use std::io;
use std::mem::offset_of;
use std::os::windows::io::OwnedHandle;
use std::ptr::{null, null_mut, NonNull};

use windows_sys::core::{IUnknown_Vtbl, BSTR, GUID, HRESULT};
use windows_sys::Win32::Foundation::{
    SysAllocStringLen, SysFreeString, SysStringLen, ERROR_DIR_NOT_EMPTY, E_OUTOFMEMORY, S_OK,
};
use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, GROUP_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION};
use windows_sys::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows_sys::Win32::System::Variant::{
    VARENUM, VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_BSTR, VT_I4,
};

use super::host::{descriptor_writable, filtered_token, FOLDER_WRITE_RIGHTS};
use super::tasks::LIMIT;
use super::Descriptor;
use crate::security::owner_allowed;
use crate::tasks::{answer_within, is_not_there, step_failed, TaskService, TasksFolder};

/// The class TaskScheduler.
const TASK_SCHEDULER: GUID = GUID::from_u128(0x0f87369f_a4e5_4cfc_bd3e_73e6154572dd);
/// The interface ITaskService.
const TASK_SERVICE: GUID = GUID::from_u128(0x2faba4c7_4da9_4013_9697_20cc3fd40f85);
/// `TASK_CREATION`'s TASK_CREATE: a name that is taken is refused.
const CREATE: i32 = 0x2;
/// `TASK_CREATION`'s TASK_DONT_ADD_PRINCIPAL_ACE: Task Scheduler adds no entry of its own to the access list.
const ADD_NO_ENTRY: i32 = 0x10;
/// `TASK_LOGON_TYPE`'s TASK_LOGON_INTERACTIVE_TOKEN, as the task's XML has it: in the user's session, no password.
const INTERACTIVE_TOKEN: i32 = 3;
/// `TASK_ENUM_FLAGS`' TASK_ENUM_HIDDEN: the hidden tasks are listed too.
const HIDDEN_TOO: i32 = 1;
/// The parts of a folder's descriptor that `is_ours` needs: the owner, the group and the access list.
const PARTS: i32 = (OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION) as i32;

/// What `DeleteFolder` gives for a folder that is not empty: ERROR_DIR_NOT_EMPTY as an HRESULT, 0x80070091.
const NOT_EMPTY: HRESULT = (0x8007_0000 | ERROR_DIR_NOT_EMPTY) as HRESULT;

/// One entry of a table that is not called here.
type Entry = *const c_void;

/// What the tables of all these interfaces begin with: the entries of IUnknown and the four of IDispatch.
#[repr(C)]
struct Dispatch {
    _unknown: IUnknown_Vtbl,
    _dispatch: [Entry; 4],
}

/// ITaskService's table, up to the last entry that is called here.
#[repr(C)]
struct ServiceTable {
    _dispatch: Dispatch,
    get_folder: unsafe extern "system" fn(*mut c_void, BSTR, *mut *mut c_void) -> HRESULT,
    /// GetRunningTasks and NewTask.
    _between: [Entry; 2],
    connect: unsafe extern "system" fn(*mut c_void, VARIANT, VARIANT, VARIANT, VARIANT) -> HRESULT,
}

/// What the tables of ITaskFolder and IRegisteredTask begin with.
#[repr(C)]
struct NamedTable {
    _dispatch: Dispatch,
    get_name: unsafe extern "system" fn(*mut c_void, *mut BSTR) -> HRESULT,
}

/// ITaskFolder's table, up to the last entry that is called here.
#[repr(C)]
struct FolderTable {
    _named: NamedTable,
    /// get_Path and GetFolder.
    _place: [Entry; 2],
    get_folders: unsafe extern "system" fn(*mut c_void, i32, *mut *mut c_void) -> HRESULT,
    create_folder: unsafe extern "system" fn(*mut c_void, BSTR, VARIANT, *mut *mut c_void) -> HRESULT,
    delete_folder: unsafe extern "system" fn(*mut c_void, BSTR, i32) -> HRESULT,
    get_task: unsafe extern "system" fn(*mut c_void, BSTR, *mut *mut c_void) -> HRESULT,
    get_tasks: unsafe extern "system" fn(*mut c_void, i32, *mut *mut c_void) -> HRESULT,
    delete_task: unsafe extern "system" fn(*mut c_void, BSTR, i32) -> HRESULT,
    register_task: unsafe extern "system" fn(
        *mut c_void,
        BSTR,
        BSTR,
        i32,
        VARIANT,
        VARIANT,
        i32,
        VARIANT,
        *mut *mut c_void,
    ) -> HRESULT,
    _register_task_definition: Entry,
    get_security_descriptor: unsafe extern "system" fn(*mut c_void, i32, *mut BSTR) -> HRESULT,
}

/// IRegisteredTask's table, up to the last entry that is called here.
#[repr(C)]
struct TaskTable {
    _named: NamedTable,
    /// From get_Path to get_Definition.
    _between: [Entry; 12],
    get_xml: unsafe extern "system" fn(*mut c_void, *mut BSTR) -> HRESULT,
}

/// The table of ITaskFolderCollection and that of IRegisteredTaskCollection, which are alike up to the last entry that
/// is called here.
#[repr(C)]
struct CollectionTable {
    _dispatch: Dispatch,
    get_count: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT,
    get_item: unsafe extern "system" fn(*mut c_void, VARIANT, *mut *mut c_void) -> HRESULT,
}

/// The entries' numbers, counted from 0 as in taskschd.h: a wrong one would call another function.
const _: () = {
    const ENTRY: usize = size_of::<Entry>();
    assert!(offset_of!(ServiceTable, get_folder) == 7 * ENTRY);
    assert!(offset_of!(ServiceTable, connect) == 10 * ENTRY);
    assert!(offset_of!(NamedTable, get_name) == 7 * ENTRY);
    assert!(offset_of!(FolderTable, get_folders) == 10 * ENTRY);
    assert!(offset_of!(FolderTable, create_folder) == 11 * ENTRY);
    assert!(offset_of!(FolderTable, delete_folder) == 12 * ENTRY);
    assert!(offset_of!(FolderTable, get_task) == 13 * ENTRY);
    assert!(offset_of!(FolderTable, get_tasks) == 14 * ENTRY);
    assert!(offset_of!(FolderTable, delete_task) == 15 * ENTRY);
    assert!(offset_of!(FolderTable, register_task) == 16 * ENTRY);
    assert!(offset_of!(FolderTable, get_security_descriptor) == 18 * ENTRY);
    assert!(offset_of!(TaskTable, get_xml) == 20 * ENTRY);
    assert!(offset_of!(CollectionTable, get_count) == 7 * ENTRY);
    assert!(offset_of!(CollectionTable, get_item) == 8 * ENTRY);
};

/// Task Scheduler on this PC, with the rights of this process. Each call runs the function of its name on a thread of
/// its own, at most for `LIMIT`: the caller's may be a window's, which has COM in another form.
/// Def: the installer's tasks, task 1. Use: `SchTasks`.
pub(super) struct Service;

impl TaskService for Service {
    fn xml(&self, task: &str) -> Result<Option<String>, String> {
        let task = task.to_string();
        answer_within(LIMIT, move || xml(&task))
    }

    fn register(&self, task: &str, xml: &str, sddl: &str) -> Result<(), String> {
        let (task, xml, sddl) = (task.to_string(), xml.to_string(), sddl.to_string());
        answer_within(LIMIT, move || register(&task, &xml, &sddl))
    }

    fn delete(&self, task: &str) -> Result<(), String> {
        let task = task.to_string();
        answer_within(LIMIT, move || delete(&task))
    }

    fn folder(&self, name: &str) -> Result<Option<TasksFolder>, String> {
        let name = name.to_string();
        answer_within(LIMIT, move || folder(&name))
    }

    fn make_folder(&self, name: &str, sddl: &str) -> Result<(), String> {
        let (name, sddl) = (name.to_string(), sddl.to_string());
        answer_within(LIMIT, move || make_folder(&name, &sddl))
    }

    fn delete_folder(&self, name: &str) -> Result<bool, String> {
        let name = name.to_string();
        answer_within(LIMIT, move || delete_folder(&name))
    }
}

/// The content of the task `task`, or None when Task Scheduler says that it or its folder is not there.
/// Def: the installer's tasks, task 1. Use: `Service`.
pub(super) fn xml(task: &str) -> Result<Option<String>, String> {
    let task = Text::new(task)?;
    // Here and below: dropped after the objects, which need it.
    let com = Com::start()?;
    let root = root_folder(&com)?;
    // SAFETY: `root` is a live ITaskFolder and `task` a live BSTR, which the call only reads. On success it writes an
    // IRegisteredTask, whose table begins as `TaskTable`, and leaves it to this function.
    let found: Result<Object<TaskTable>, Failed> =
        unsafe { object("GetTask", |made| (root.table().get_task)(root.raw(), task.0, made)) };
    let Some(found) = unless_missing(found)? else { return Ok(None) };
    // SAFETY: `found` is a live IRegisteredTask, and the call leaves the BSTR that it writes to this function.
    let xml = unsafe { text("get_Xml", |made| (found.table().get_xml)(found.raw(), made)) }?;
    Ok(Some(xml))
}

/// Makes the task `path`, such as `folder\name`, with the content `xml` and the security descriptor `sddl`. A name that
/// is taken is an error, 0x800700b7, and the task that has it stays as it was. A registration over that task would
/// replace its content, but Windows, against its own description (MS-TSCH, part 3.2.5.4.2), leaves the owner and the
/// access list as they were, whatever `sddl` says. Needs raised rights for a task that asks for the highest. Folders of
/// `path` that are missing are made too. The same part gives them `sddl` as well, but in the trial such a folder had
/// the access list that it inherits. One that is there keeps its own.
/// Def: the desktop app's shell, task 5. Use: `Service`.
pub(super) fn register(path: &str, xml: &str, sddl: &str) -> Result<(), String> {
    let (path, xml, sddl) = (Text::new(path)?, Text::new(xml)?, Text::new(sddl)?);
    let nothing = VARIANT::default();
    let com = Com::start()?;
    let root = root_folder(&com)?;
    // SAFETY: `root` is a live ITaskFolder. The three texts are live BSTRs, which the call only reads, the one in the
    // VARIANT too; the empty VARIANTs own nothing and stand for the user in the XML and no password. On success it
    // writes an IRegisteredTask, whose table begins with IDispatch's entries, and leaves it to this function.
    let _registered: Object<Dispatch> = unsafe {
        object("RegisterTask", |made| {
            (root.table().register_task)(
                root.raw(),
                path.0,
                xml.0,
                CREATE | ADD_NO_ENTRY,
                nothing,
                nothing,
                INTERACTIVE_TOKEN,
                sddl.variant(),
                made,
            )
        })?
    };
    Ok(())
}

/// Removes the task `task`. One that Task Scheduler says is not there is as good as removed.
/// Def: the installer's tasks, task 1. Use: `Service`.
pub(super) fn delete(task: &str) -> Result<(), String> {
    let task = Text::new(task)?;
    let com = Com::start()?;
    let root = root_folder(&com)?;
    // SAFETY: `root` is a live ITaskFolder and `task` a live BSTR, which the call only reads. The flags must be 0.
    let code = unsafe { (root.table().delete_task)(root.raw(), task.0, 0) };
    unless_missing(succeeded("DeleteTask", code))?;
    Ok(())
}

/// What the folder `name` is like, or None when Task Scheduler says that it is not there.
/// Def: the installer's tasks, task 1. Use: `Service`.
pub(super) fn folder(name: &str) -> Result<Option<TasksFolder>, String> {
    let com = Com::start()?;
    let service = connect(&com)?;
    let Some(folder) = unless_missing(open_folder(&service, &format!(r"\{name}")))? else { return Ok(None) };
    // Without the token nothing can be said of any folder, so that is an error and not an answer.
    let token = filtered_token().map_err(|error| format!("the user's token could not be read: {error}"))?;
    // A descriptor that cannot be judged is not ours, as for the programs' folder (W17).
    let ours = is_ours(&descriptor_of(&folder)?, &token).unwrap_or(false);
    // SAFETY: `folder` is a live ITaskFolder. On success the call writes an IRegisteredTaskCollection, whose table
    // begins as `CollectionTable`, and leaves it to this function.
    let tasks: Object<CollectionTable> =
        unsafe { object("GetTasks", |made| (folder.table().get_tasks)(folder.raw(), HIDDEN_TOO, made)) }?;
    // SAFETY: as above, with an ITaskFolderCollection. The flags must be 0.
    let folders: Object<CollectionTable> =
        unsafe { object("GetFolders", |made| (folder.table().get_folders)(folder.raw(), 0, made)) }?;
    let mut holds = names(&tasks)?;
    holds.extend(names(&folders)?);
    Ok(Some(TasksFolder { ours, holds }))
}

/// Makes the folder `name` with the security descriptor `sddl`. A name that is taken is an error, 0x800700b7.
/// Def: the installer's tasks, task 1. Use: `Service`.
pub(super) fn make_folder(name: &str, sddl: &str) -> Result<(), String> {
    let sddl = Text::new(sddl)?;
    create_folder(name, sddl.variant())
}

/// Makes the folder `name`. `rights` is empty or holds the text of a security descriptor, and stays the caller's.
fn create_folder(name: &str, rights: VARIANT) -> Result<(), String> {
    let name = Text::new(name)?;
    let com = Com::start()?;
    let root = root_folder(&com)?;
    // SAFETY: `root` is a live ITaskFolder and `name` a live BSTR, which the call only reads, as it does the BSTR that
    // `rights` may hold. On success it writes an ITaskFolder, whose table begins with IDispatch's entries, and leaves
    // it to this function.
    let _made: Object<Dispatch> = unsafe {
        object("CreateFolder", |made| (root.table().create_folder)(root.raw(), name.0, rights, made))?
    };
    Ok(())
}

/// Removes the folder `name`. False when it stays because it is not empty, which Windows also says when `folder` lists
/// nothing in it. Def: the installer's tasks, task 1. Use: `Service`.
pub(super) fn delete_folder(name: &str) -> Result<bool, String> {
    let name = Text::new(name)?;
    let com = Com::start()?;
    let root = root_folder(&com)?;
    // SAFETY: `root` is a live ITaskFolder and `name` a live BSTR, which the call only reads. The flags must be 0.
    let code = unsafe { (root.table().delete_folder)(root.raw(), name.0, 0) };
    if code == NOT_EMPTY {
        return Ok(false);
    }
    succeeded("DeleteFolder", code)?;
    Ok(true)
}

/// Asks Task Scheduler for its own folder, and so says whether it answers. It changes nothing.
/// Def: the desktop app's engine part, task 10. Use: `SchTasks`.
pub(super) fn reach() -> Result<(), String> {
    let com = Com::start()?;
    root_folder(&com)?;
    Ok(())
}

/// Whether `sddl` is the descriptor of a folder of ours (TS-R4). `token` is `filtered_token`'s. Err when the descriptor
/// cannot be read or judged.
fn is_ours(sddl: &str, token: &OwnedHandle) -> io::Result<bool> {
    let descriptor = Descriptor::from_sddl(sddl)?;
    Ok(owner_allowed(&descriptor.owner()?) && !descriptor_writable(descriptor.as_ptr(), token, FOLDER_WRITE_RIGHTS)?)
}

/// Task Scheduler on this PC, with the rights of this thread. It must be dropped before `_com`.
fn connect(_com: &Com) -> Result<Object<ServiceTable>, Failed> {
    // SAFETY: both GUIDs outlive the call, and no outer object is given. On success the call writes an ITaskService,
    // whose table begins as `ServiceTable`, and leaves it to this function.
    let service: Object<ServiceTable> = unsafe {
        object("CoCreateInstance", |made| {
            CoCreateInstance(&TASK_SCHEDULER, null_mut(), CLSCTX_INPROC_SERVER, &TASK_SERVICE, made)
        })?
    };
    let nothing = VARIANT::default();
    // SAFETY: `service` is a live ITaskService. Four empty VARIANTs, which own nothing, stand for this computer and
    // the token that this thread has now.
    let code = unsafe { (service.table().connect)(service.raw(), nothing, nothing, nothing, nothing) };
    succeeded("Connect", code)?;
    Ok(service)
}

/// Task Scheduler's folder `path`, which begins with a backslash.
fn open_folder(service: &Object<ServiceTable>, path: &str) -> Result<Object<FolderTable>, Failed> {
    let path = Text::new(path)?;
    // SAFETY: `service` is a live ITaskService and `path` a live BSTR, which the call only reads. On success it writes
    // an ITaskFolder, whose table begins as `FolderTable`, and leaves it to this function.
    unsafe { object("GetFolder", |made| (service.table().get_folder)(service.raw(), path.0, made)) }
}

/// Task Scheduler's own folder `\`, which every other one is in. It must be dropped before `com`.
fn root_folder(com: &Com) -> Result<Object<FolderTable>, Failed> {
    open_folder(&connect(com)?, r"\")
}

/// The security descriptor of `folder` as a text, with its `PARTS`.
fn descriptor_of(folder: &Object<FolderTable>) -> Result<String, Failed> {
    // SAFETY: `folder` is a live ITaskFolder, and the call leaves the BSTR that it writes to this function.
    unsafe {
        text("GetSecurityDescriptor", |made| (folder.table().get_security_descriptor)(folder.raw(), PARTS, made))
    }
}

/// The names of the tasks or folders in `collection`, which counts from 1.
fn names(collection: &Object<CollectionTable>) -> Result<Vec<String>, Failed> {
    let mut count = 0;
    // SAFETY: `collection` is a live collection, and the call writes the number to `count`.
    let code = unsafe { (collection.table().get_count)(collection.raw(), &mut count) };
    succeeded("get_Count", code)?;
    let name = |index| {
        // SAFETY: as above. On success the call writes an ITaskFolder or an IRegisteredTask, whose tables both begin as
        // `NamedTable`, and leaves it to this function.
        let item: Object<NamedTable> = unsafe {
            object("get_Item", |made| (collection.table().get_item)(collection.raw(), number(index), made))?
        };
        // SAFETY: `item` is a live object of one of the two, and the call leaves the BSTR that it writes to this
        // function.
        unsafe { text("get_Name", |made| (item.table().get_name)(item.raw(), made)) }
    };
    (1..=count).map(name).collect()
}

/// A step that failed. It keeps its code, which may say that something is only not there.
struct Failed {
    step: &'static str,
    code: HRESULT,
}

impl From<Failed> for String {
    fn from(failed: Failed) -> String {
        step_failed(failed.step, failed.code)
    }
}

/// Err unless `code` is S_OK.
fn succeeded(step: &'static str, code: HRESULT) -> Result<(), Failed> {
    if code == S_OK {
        Ok(())
    } else {
        Err(Failed { step, code })
    }
}

/// None in place of the failure that says that something is not there (TS-R2). Only the outcome of the look itself, or
/// of the removal, belongs here: the same code of an earlier step says nothing about the thing.
fn unless_missing<T>(outcome: Result<T, Failed>) -> Result<Option<T>, Failed> {
    match outcome {
        Ok(found) => Ok(Some(found)),
        Err(failed) if is_not_there(failed.code) => Ok(None),
        Err(failed) => Err(failed),
    }
}

/// COM on this thread, until the drop.
struct Com;

impl Com {
    fn start() -> Result<Com, Failed> {
        // SAFETY: the reserved pointer is null, as the call demands.
        let code = unsafe { CoInitializeEx(null(), COINIT_MULTITHREADED as u32) };
        // S_FALSE, which says that COM was started here before, is a success too and needs its own end.
        if code < 0 {
            return Err(Failed { step: "CoInitializeEx", code });
        }
        Ok(Com)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: `start` succeeded on this thread, which the value never leaves, and this is its one counterpart.
        unsafe { CoUninitialize() };
    }
}

/// A text as COM takes and gives it (a BSTR), freed on drop. A null one, which only a call can give, is empty.
struct Text(BSTR);

impl Text {
    fn new(text: &str) -> Result<Text, Failed> {
        let units: Vec<u16> = text.encode_utf16().collect();
        let refused = || Failed { step: "SysAllocStringLen", code: E_OUTOFMEMORY };
        let length = u32::try_from(units.len()).map_err(|_| refused())?;
        // SAFETY: `units` holds `length` units, which the call copies.
        let made = unsafe { SysAllocStringLen(units.as_ptr(), length) };
        if made.is_null() {
            return Err(refused());
        }
        Ok(Text(made))
    }

    /// The text as a VARIANT, which is only valid while this value lives and must not be cleared.
    fn variant(&self) -> VARIANT {
        variant(VT_BSTR, VARIANT_0_0_0 { bstrVal: self.0 })
    }

    fn content(&self) -> String {
        if self.0.is_null() {
            return String::new();
        }
        // SAFETY: the BSTR is not null and lives as long as `self`; it holds as many units as SysStringLen says, which
        // nobody changes.
        let units = unsafe { std::slice::from_raw_parts(self.0, SysStringLen(self.0) as usize) };
        String::from_utf16_lossy(units)
    }
}

impl Drop for Text {
    fn drop(&mut self) {
        // SAFETY: the BSTR came from SysAllocStringLen or from a call that leaves it to its caller, or is null, which
        // the call ignores. Nobody else frees it.
        unsafe { SysFreeString(self.0) };
    }
}

/// `number` as a VARIANT, which owns nothing.
fn number(number: i32) -> VARIANT {
    variant(VT_I4, VARIANT_0_0_0 { lVal: number })
}

/// A VARIANT of the type `vt`, whose member `content` holds.
fn variant(vt: VARENUM, content: VARIANT_0_0_0) -> VARIANT {
    let typed = VARIANT_0_0 { vt, Anonymous: content, ..Default::default() };
    VARIANT { Anonymous: VARIANT_0 { Anonymous: typed } }
}

/// The text that `call` writes to the address it is given.
///
/// # Safety
///
/// `call` writes nothing to the address, or a BSTR that it leaves to its caller.
unsafe fn text(step: &'static str, call: impl FnOnce(*mut BSTR) -> HRESULT) -> Result<String, Failed> {
    let mut made = Text(null());
    let code = call(&mut made.0);
    succeeded(step, code)?;
    Ok(made.content())
}

/// A COM object whose table begins as `T`. It holds one reference, given back on drop.
struct Object<T>(NonNull<*const T>);

impl<T> Object<T> {
    fn raw(&self) -> *mut c_void {
        self.0.as_ptr().cast()
    }

    fn table(&self) -> &T {
        // SAFETY: an object begins with the address of its table, which stays as it is while a reference is held; that
        // the table begins as `T` is what `object` demands of its caller.
        unsafe { &**self.0.as_ptr() }
    }
}

impl<T> Drop for Object<T> {
    fn drop(&mut self) {
        // SAFETY: the table of every object begins with IUnknown's entries. The reference is this value's own, and
        // nothing uses the object after it.
        unsafe {
            let table = *self.0.as_ptr().cast::<*const IUnknown_Vtbl>();
            ((*table).Release)(self.raw());
        }
    }
}

/// The object that `call` writes to the address it is given. Only S_OK counts: RegisterTask has positive codes too,
/// which say that the task is registered but will not start as it should.
///
/// # Safety
///
/// `call` writes nothing to the address, or a live COM object whose table begins as `T`, with one reference that it
/// leaves to its caller.
unsafe fn object<T>(
    step: &'static str,
    call: impl FnOnce(*mut *mut c_void) -> HRESULT,
) -> Result<Object<T>, Failed> {
    let mut made = null_mut();
    let code = call(&mut made);
    // Owned before the code is looked at, so that what came with a positive code is given back too.
    match NonNull::new(made.cast()).map(Object) {
        Some(object) if code == S_OK => Ok(object),
        _ => Err(Failed { step, code }),
    }
}

/// CI's Windows runner has raised rights from the start, so folders and tasks are really made and removed here. What an
/// ordinary program can do is tried on a thread with a token without these rights (`as_ordinary_user`). Task Scheduler
/// takes the caller from the thread that connects, so the functions of this file are called there, and not `Service`,
/// which starts a thread of its own.
#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;
    use crate::security::{tasks_folder_sddl, test_name};
    use crate::win::resist::as_ordinary_user;
    use crate::win::{own_token, read_descriptor};

    /// A folder in Task Scheduler of one test's own. A drop takes it away with all that is in it, whatever the test
    /// left.
    struct Made {
        name: String,
    }

    impl Made {
        /// The name alone: nothing is made yet.
        fn nothing(tag: &str) -> Made {
            Made { name: test_name(tag) }
        }

        /// A folder as lazymkv makes its own.
        fn folder(tag: &str) -> Made {
            let made = Made::nothing(tag);
            assert_eq!(Service.make_folder(&made.name, &tasks_folder_sddl(&user())), Ok(()));
            made
        }

        /// The full name of `what` in the folder.
        fn inside(&self, what: &str) -> String {
            format!(r"{}\{what}", self.name)
        }

        /// What `Service` says of the folder, which must be there.
        fn found(&self) -> TasksFolder {
            Service.folder(&self.name).unwrap().expect("the folder is not there")
        }
    }

    /// It ignores every error: it also runs while a failed assertion unwinds, when a panic would end all tests.
    impl Drop for Made {
        fn drop(&mut self) {
            if let Ok(Some(folder)) = Service.folder(&self.name) {
                for held in folder.holds {
                    let held = self.inside(&held);
                    let _ = Service.delete(&held);
                    let _ = Service.delete_folder(&held);
                }
            }
            let _ = Service.delete_folder(&self.name);
        }
    }

    fn user() -> String {
        own_token().unwrap().user_sid
    }

    /// The XML of a task without a trigger and without raised rights, which every user may register. It names no
    /// descriptor. A run of the tests that is cut off leaves nothing harmful behind.
    fn content(hidden: bool) -> String {
        let user = user();
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\
             <Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\"><Triggers/>\
             <Principals><Principal id=\"Author\"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType>\
             <RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><Hidden>{hidden}</Hidden></Settings>\
             <Actions Context=\"Author\"><Exec><Command>hostname.exe</Command><Arguments>Zoé</Arguments></Exec>\
             </Actions></Task>"
        )
    }

    fn sorted(mut names: Vec<String>) -> Vec<String> {
        names.sort();
        names
    }

    /// The owner of the folder `name`, read without the judgement under test, and its descriptor as a text without the
    /// user, for a test that fails.
    fn owner_of_folder(name: &str) -> (String, String) {
        let com = Com::start().map_err(String::from).unwrap();
        let folder = connect(&com).and_then(|service| open_folder(&service, &format!(r"\{name}")));
        let sddl = folder.and_then(|folder| descriptor_of(&folder)).map_err(String::from).unwrap();
        let owner = read_descriptor(Descriptor::from_sddl(&sddl).unwrap().as_ptr()).owner;
        (owner, sddl.replace(&user(), "the user"))
    }

    #[test]
    fn what_is_not_there_is_no_error() {
        let folder = test_name("service-none");
        let task = format!(r"{folder}\engine");
        assert_eq!(Service.xml(&task), Ok(None)); // no folder either: 0x80070003
        assert_eq!(Service.xml(&folder), Ok(None)); // 0x80070002
        assert_eq!(Service.delete(&task), Ok(()));
        assert_eq!(Service.delete(&folder), Ok(()));
        assert!(matches!(Service.folder(&folder), Ok(None)));
    }

    #[test]
    fn a_task_is_read_and_removed() {
        let made = Made::folder("service-task");
        let task = made.inside("task");
        assert_eq!(Service.register(&task, &content(false), ""), Ok(()));
        let xml = Service.xml(&task).unwrap().expect("the task is not there");
        assert!(xml.contains("<Command>hostname.exe</Command>") && xml.contains("<Arguments>Zoé</Arguments>"));
        assert_eq!(Service.delete(&task), Ok(()));
        assert_eq!(Service.xml(&task), Ok(None));
    }

    #[test]
    fn a_folder_with_our_rights_is_ours() {
        let made = Made::folder("service-ours");
        let folder = made.found();
        let (_, shown) = owner_of_folder(&made.name);
        assert!(folder.ours && folder.holds.is_empty(), "{:?}: {shown}", folder.holds);
        let again = Service.make_folder(&made.name, &tasks_folder_sddl(&user())).unwrap_err();
        assert_eq!(again, "CreateFolder failed with 0x800700b7");
    }

    /// TS-R4: whoever wrote the text, and in whatever way.
    #[test]
    fn a_folder_is_ours_by_its_owner_and_by_what_an_ordinary_program_may_do() {
        let (user, token) = (user(), filtered_token().unwrap());
        let (system, administrators) = ("(A;OICI;FA;;;SY)", "(A;OICI;FA;;;BA)");
        let made = format!("{system}{administrators}(A;OICI;FRFX;;;{user})");
        let cases = [
            ("as we make it", "BA", made.clone(), true),
            ("another account owns it", "S-1-5-21-1-2-3-4", made, false),
            ("Windows owns it", "SY", format!("{administrators}{system}"), true),
            ("everybody may read", "BA", format!("{administrators}(A;;GRGX;;;WD)"), true),
            ("a right only for what is made in it", "BA", format!("{administrators}(A;OICIIO;GA;;;CO)"), true),
            ("the user owns it", &user, format!("{system}{administrators}"), false),
            ("the user may do everything", "BA", format!("{administrators}(A;OICI;FA;;;{user})"), false),
            ("the same, as a general right", "BA", format!("{administrators}(A;OICI;GA;;;{user})"), false),
            ("every user may make tasks", "BA", format!("{administrators}(A;;0x2;;;AU)"), false),
            ("everybody may change the list", "BA", format!("{administrators}(A;;WD;;;WD)"), false),
        ];
        for (what, owner, entries, ours) in cases {
            assert_eq!(is_ours(&format!("O:{owner}G:BAD:P{entries}"), &token).unwrap(), ours, "{what}");
        }
    }

    #[test]
    fn a_hidden_task_and_a_folder_are_listed() {
        let made = Made::folder("service-holds");
        assert_eq!(Service.register(&made.inside("hidden"), &content(true), ""), Ok(()));
        assert_eq!(Service.make_folder(&made.inside("inner"), &tasks_folder_sddl(&user())), Ok(()));
        assert_eq!(sorted(made.found().holds), ["hidden", "inner"]);
        assert_eq!(Service.delete_folder(&made.name), Ok(false));
    }

    /// The design, part 6.5, point 5: what the maker of a folder can still do once it was made anew.
    #[test]
    fn the_maker_of_a_folder_has_no_hold_on_the_new_one() {
        let made = Made::nothing("service-maker");
        let (name, theirs) = (&made.name, made.inside("theirs"));
        // COM itself starts with the process's rights, so that only the calls below have the ordinary ones.
        let _com = Com::start().map_err(String::from).unwrap();
        // With no rights given, the folder gets those that Windows lets it inherit.
        assert_eq!(as_ordinary_user(|| create_folder(name, VARIANT::default())), Ok(()));
        let (owner, shown) = owner_of_folder(name);
        assert!(owner == user(), "proves nothing: the folder is not the user's: {shown}");
        let made_theirs = as_ordinary_user(|| create_folder(&theirs, VARIANT::default()));
        assert_eq!(made_theirs, Ok(()), "proves nothing: {shown}");
        let folder = made.found();
        assert!(!folder.ours && folder.holds == ["theirs"], "{:?}: {shown}", folder.holds);

        assert_eq!(Service.delete_folder(&theirs), Ok(true));
        assert_eq!(Service.delete_folder(name), Ok(true));
        assert_eq!(Service.make_folder(name, &tasks_folder_sddl(&user())), Ok(()));
        let made_theirs = as_ordinary_user(|| create_folder(&theirs, VARIANT::default()));
        assert_eq!(made_theirs, Err("CreateFolder failed with 0x80070005".into()));
        // This proves nothing by itself: on CI's machine it is refused in the first folder too.
        let registered = as_ordinary_user(|| register(&theirs, &content(false), ""));
        assert_eq!(registered, Err("RegisterTask failed with 0x80070005".into()));
        let deleted = as_ordinary_user(|| delete_folder(name));
        assert_eq!(deleted, Err("DeleteFolder failed with 0x80070005".into()));
        assert!(made.found().ours);
    }

    /// For CI's log. Not through `eprintln!`, which the test harness keeps to itself when a test passes.
    fn print(line: String) {
        std::io::stderr().write_all(format!("{line}\n").as_bytes()).unwrap();
    }

    /// TS-R8: a task as an ordinary program could leave it. The folder's list does not name it, and neither it nor the
    /// folder can be removed. It stays on the machine, so only GitHub's, which is thrown away, gets one.
    #[test]
    fn a_task_that_leaves_out_administrators() {
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            return;
        }
        let made = Made::folder("service-alone");
        let task = made.inside("alone");
        assert_eq!(Service.register(&task, &content(false), &format!("O:{}D:P(A;;FA;;;SY)", user())), Ok(()));
        let xml = Service.xml(&task).map(|found| found.map(|_| "its XML"));
        print(format!("TS-R8, the task without administrators: Service.xml {xml:?}"));
        assert_eq!(Service.delete(&task), Err("DeleteTask failed with 0x80070005".into()));
        assert!(made.found().holds.is_empty());
        assert_eq!(Service.delete_folder(&made.name), Ok(false));
    }

    /// The design, part 6.5, point 5: a folder as an ordinary program could leave it is made anew, or the error names
    /// it. CI says which; the assertions then name it.
    #[test]
    fn a_folder_that_leaves_out_administrators() {
        let made = Made::nothing("service-shut");
        let (name, user) = (&made.name, user());
        let _com = Com::start().map_err(String::from).unwrap();
        let shut = as_ordinary_user(|| make_folder(name, &format!("O:{user}D:P(A;OICI;FA;;;{user})")));
        let found = Service.folder(name);
        let deleted = Service.delete_folder(name);
        let anew = Service.make_folder(name, &tasks_folder_sddl(&user));
        // Its owner can take it away when administrators cannot. A folder made anew goes with `made`.
        let by_owner = deleted.is_err().then(|| as_ordinary_user(|| delete_folder(name)));
        print(format!(
            "TS-R8, the folder without administrators: made by the user {shut:?}, Service.folder {found:?}, \
             Service.delete_folder {deleted:?}, Service.make_folder {anew:?}, removed by its owner {by_owner:?}"
        ));
    }
}
