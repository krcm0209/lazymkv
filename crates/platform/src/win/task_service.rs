//! Task Scheduler's own interface, as far as making a task and asking for an answer need it (the desktop app's design,
//! part 7.1; Rulings SH-E18 and SH-E23). Its `RegisterTask` can be told to refuse a name that is taken and to add
//! nothing to the access list, and it takes the XML without a file. windows-sys has no COM interfaces, so the tables of
//! the two that are needed stand here, as in Microsoft's taskschd.h.

use std::ffi::c_void;
use std::mem::offset_of;
use std::ptr::{null, null_mut, NonNull};

use windows_sys::core::{IUnknown_Vtbl, BSTR, GUID, HRESULT};
use windows_sys::Win32::Foundation::{SysAllocStringLen, SysFreeString, E_OUTOFMEMORY, S_OK};
use windows_sys::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows_sys::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_BSTR};

use crate::tasks::step_failed;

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

/// One entry of a table that is not called here.
type Entry = *const c_void;

/// What the tables of both interfaces begin with: the entries of IUnknown and the four of IDispatch.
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

/// ITaskFolder's table, up to the last entry that is called here.
#[repr(C)]
struct FolderTable {
    _dispatch: Dispatch,
    /// get_Name, get_Path, GetFolder, GetFolders, CreateFolder, DeleteFolder, GetTask, GetTasks and DeleteTask.
    _between: [Entry; 9],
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
}

/// The entries' numbers, counted from 0 as in taskschd.h: a wrong one would call another function.
const _: () = {
    const ENTRY: usize = size_of::<Entry>();
    assert!(offset_of!(ServiceTable, get_folder) == 7 * ENTRY);
    assert!(offset_of!(ServiceTable, connect) == 10 * ENTRY);
    assert!(offset_of!(FolderTable, register_task) == 16 * ENTRY);
};

/// Makes the task `path`, such as `folder\name`, with the content `xml` and the security descriptor `sddl`. A name that
/// is taken is an error, 0x800700b7, and the task that has it stays as it was. A registration over that task would
/// replace its content, but Windows, against its own description (MS-TSCH, part 3.2.5.4.2), leaves the owner and the
/// access list as they were, whatever `sddl` says. Needs raised rights for a task that asks for the highest. Folders of
/// `path` that are missing are made too. The same part gives them `sddl` as well, but in the trial such a folder had
/// the access list that it inherits. One that is there keeps its own.
///
/// It starts COM for its thread, which may not have been set up for COM in another way, so it is called on a thread of
/// its own; it also has no limit of its own (`tasks::answer_within` gives it both). A process with raised rights gets
/// the class from the machine's registration only, never from the user's, which any program of the user can change:
/// "The COM Elevation Moniker" says it of a process raised by User Account Control, and "Merged View of
/// HKEY_CLASSES_ROOT" of one with User Account Control off. Err names the step and its HRESULT.
/// Def: the desktop app's shell, task 5. Use: `SchTasks`.
pub(crate) fn register_task(path: &str, xml: &str, sddl: &str) -> Result<(), String> {
    let (path, xml, sddl) = (Text::new(path)?, Text::new(xml)?, Text::new(sddl)?);
    let nothing = VARIANT::default();
    // Dropped after the objects below, which need it.
    let com = Com::start()?;
    let folder = root_folder(&com)?;
    // SAFETY: `folder` is a live ITaskFolder. The three texts are live BSTRs, which the call only reads, the one in the
    // VARIANT too; the empty VARIANTs own nothing and stand for the user in the XML and no password. On success it
    // writes an IRegisteredTask, whose table begins with IDispatch's entries, and leaves it to this function.
    let _registered: Object<Dispatch> = unsafe {
        object("RegisterTask", |made| {
            (folder.table().register_task)(
                folder.raw(),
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

/// Asks Task Scheduler for its own folder, and so says whether it answers. It changes nothing. As `register_task` it is
/// called on a thread of its own, and has no limit of its own. Err names the step and its HRESULT.
/// Def: the desktop app's engine part, task 10. Use: `SchTasks`.
pub(crate) fn reach() -> Result<(), String> {
    let com = Com::start()?;
    root_folder(&com).map(drop)
}

/// Task Scheduler's own folder `\`, which every other one is in, with the rights of this process. It must be dropped
/// before `_com`. Err names the step and its HRESULT.
fn root_folder(_com: &Com) -> Result<Object<FolderTable>, String> {
    let (root, nothing) = (Text::new(r"\")?, VARIANT::default());
    // SAFETY: both GUIDs outlive the call, and no outer object is given. On success the call writes an ITaskService,
    // whose table begins as `ServiceTable`, and leaves it to this function.
    let service: Object<ServiceTable> = unsafe {
        object("CoCreateInstance", |made| {
            CoCreateInstance(&TASK_SCHEDULER, null_mut(), CLSCTX_INPROC_SERVER, &TASK_SERVICE, made)
        })?
    };
    // SAFETY: `service` is a live ITaskService. Four empty VARIANTs, which own nothing, stand for this computer and
    // this process's own token.
    let code = unsafe { (service.table().connect)(service.raw(), nothing, nothing, nothing, nothing) };
    if code != S_OK {
        return Err(step_failed("Connect", code));
    }
    // SAFETY: `service` is a live ITaskService and `root` a live BSTR, which the call only reads. On success it writes
    // an ITaskFolder, whose table begins as `FolderTable`, and leaves it to this function.
    unsafe { object("GetFolder", |made| (service.table().get_folder)(service.raw(), root.0, made)) }
}

/// COM on this thread, until the drop.
struct Com;

impl Com {
    fn start() -> Result<Com, String> {
        // SAFETY: the reserved pointer is null, as the call demands.
        let code = unsafe { CoInitializeEx(null(), COINIT_MULTITHREADED as u32) };
        // S_FALSE, which says that COM was started here before, is a success too and needs its own end.
        if code < 0 {
            return Err(step_failed("CoInitializeEx", code));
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

/// A text as COM takes it (a BSTR), freed on drop.
struct Text(BSTR);

impl Text {
    fn new(text: &str) -> Result<Text, String> {
        let units: Vec<u16> = text.encode_utf16().collect();
        let refused = || step_failed("SysAllocStringLen", E_OUTOFMEMORY);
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
        let content = VARIANT_0_0_0 { bstrVal: self.0 };
        let typed = VARIANT_0_0 { vt: VT_BSTR, Anonymous: content, ..Default::default() };
        VARIANT { Anonymous: VARIANT_0 { Anonymous: typed } }
    }
}

impl Drop for Text {
    fn drop(&mut self) {
        // SAFETY: the BSTR came from SysAllocStringLen, and nobody else frees it.
        unsafe { SysFreeString(self.0) };
    }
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
unsafe fn object<T>(step: &str, call: impl FnOnce(*mut *mut c_void) -> HRESULT) -> Result<Object<T>, String> {
    let mut made = null_mut();
    let code = call(&mut made);
    // Owned before the code is looked at, so that what came with a positive code is given back too.
    match NonNull::new(made.cast()).map(Object) {
        Some(object) if code == S_OK => Ok(object),
        _ => Err(step_failed(step, code)),
    }
}
