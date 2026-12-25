//! Two brokers reached through COM, connect only: the WMI locator connected to `ROOT\CIMV2` (no query, no method
//! call), and the Task Scheduler connected with empty arguments (no folder, no task read or made).
//!
//! windows-sys declares the COM calls and the class identifiers but no interface's method table, so the two used here
//! are declared by hand, each complete up to the last method called, every earlier slot present in order.

use std::ffi::c_void;
use std::ptr::null_mut;

use windows_sys::core::{GUID, HRESULT};
use windows_sys::Win32::Foundation::{SysAllocString, SysFreeString, E_OUTOFMEMORY};
use windows_sys::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT, COINIT_MULTITHREADED,
};
use windows_sys::Win32::System::Variant::VARIANT;

use super::zs;
use crate::probe::{Broker, Report};

/// The class and interface identifiers, the values of Microsoft's wbemcli.h and taskschd.h (as the trial wrote them).
const CLSID_WBEM_LOCATOR: GUID = GUID::from_u128(0x4590f811_1d3a_11d0_891f_00aa004b2e24);
const IID_IWBEM_LOCATOR: GUID = GUID::from_u128(0xdc12a687_737f_11cf_884d_00aa004b2e24);
const CLSID_TASK_SCHEDULER: GUID = GUID::from_u128(0x0f87369f_a4e5_4cfc_bd3e_73e6154572dd);
const IID_ITASK_SERVICE: GUID = GUID::from_u128(0x2faba4c7_4da9_4013_9697_20cc3fd40f85);

/// This thread inside a COM apartment, left when dropped (after every object made in it is released).
pub(crate) struct Apartment;

impl Apartment {
    /// Enters an apartment of the kind `flags` names; the failed HRESULT otherwise.
    pub(crate) fn enter(flags: COINIT) -> Result<Apartment, HRESULT> {
        // SAFETY: no reserved pointer; the flags name the apartment's kind.
        let hr = unsafe { CoInitializeEx(std::ptr::null(), flags as u32) };
        if hr < 0 {
            return Err(hr);
        }
        Ok(Apartment)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: the apartment was entered by `enter` (S_OK or S_FALSE) and is left once, here.
        unsafe { CoUninitialize() };
    }
}

/// `IUnknown`'s three methods, the first slots of every interface ("IUnknown interface (unknwn.h)",
/// learn.microsoft.com/windows/win32/api/unknwn/nn-unknwn-iunknown).
#[repr(C)]
struct UnknownMethods {
    _query_interface: *const c_void,
    _add_ref: *const c_void,
    release: unsafe extern "system" fn(this: *mut c_void) -> u32,
}

/// `IDispatch`'s four methods, after IUnknown's ("IDispatch interface (oaidl.h)",
/// learn.microsoft.com/windows/win32/api/oaidl/nn-oaidl-idispatch). None is called here.
#[repr(C)]
struct DispatchMethods {
    _get_type_info_count: *const c_void,
    _get_type_info: *const c_void,
    _get_ids_of_names: *const c_void,
    _invoke: *const c_void,
}

/// `IWbemLocator`: IUnknown's methods, then `ConnectServer`, its only one ("IWbemLocator interface (wbemcli.h)",
/// learn.microsoft.com/windows/win32/api/wbemcli/nn-wbemcli-iwbemlocator; the parameters from "IWbemLocator::
/// ConnectServer method", learn.microsoft.com/windows/win32/api/wbemcli/nf-wbemcli-iwbemlocator-connectserver).
#[repr(C)]
struct WbemLocatorMethods {
    _unknown: UnknownMethods,
    connect_server: unsafe extern "system" fn(
        this: *mut c_void,
        network_resource: *const u16,
        user: *const u16,
        password: *const u16,
        locale: *const u16,
        security_flags: i32,
        authority: *const u16,
        context: *mut c_void,
        namespace: *mut *mut c_void,
    ) -> HRESULT,
}

/// `ITaskService`: IUnknown's and IDispatch's methods, then `GetFolder`, `GetRunningTasks`, `NewTask` and `Connect`
/// in the order of taskschd.h ("ITaskService interface (taskschd.h)",
/// learn.microsoft.com/windows/win32/api/taskschd/nn-taskschd-itaskservice, which lists them by name; the order and
/// "ITaskService::Connect method", learn.microsoft.com/windows/win32/api/taskschd/nf-taskschd-itaskservice-connect,
/// give the four VARIANT parameters). The methods after `Connect` are not declared.
#[repr(C)]
struct TaskServiceMethods {
    _unknown: UnknownMethods,
    _dispatch: DispatchMethods,
    _get_folder: *const c_void,
    _get_running_tasks: *const c_void,
    _new_task: *const c_void,
    connect: unsafe extern "system" fn(
        this: *mut c_void,
        server: VARIANT,
        user: VARIANT,
        domain: VARIANT,
        password: VARIANT,
    ) -> HRESULT,
}

/// A COM object this probe holds one reference to, released when dropped.
struct Object(*mut c_void);

impl Object {
    /// The object's method table, read as `M`.
    ///
    /// # Safety
    /// The object implements an interface whose method table starts with `M`'s layout.
    unsafe fn methods<M>(&self) -> &M {
        // SAFETY: a COM object's first field points at its method table; the caller names its layout.
        unsafe { &**self.0.cast::<*const M>() }
    }
}

impl Drop for Object {
    fn drop(&mut self) {
        // SAFETY: every interface starts with IUnknown's methods.
        let release = unsafe { self.methods::<UnknownMethods>() }.release;
        // SAFETY: this value holds one reference, given back once, here.
        unsafe { release(self.0) };
    }
}

/// Makes the in-process object of class `class` and asks it for `interface`.
fn create(class: &GUID, interface: &GUID) -> Result<Object, HRESULT> {
    let mut p: *mut c_void = null_mut();
    // SAFETY: both identifiers are valid; no outer object; `p` receives the interface pointer.
    let hr = unsafe { CoCreateInstance(class, null_mut(), CLSCTX_INPROC_SERVER, interface, &mut p) };
    if hr < 0 {
        return Err(hr);
    }
    if p.is_null() {
        return Err(E_OUTOFMEMORY);
    }
    Ok(Object(p))
}

/// A string COM allocates (a BSTR), freed when dropped.
struct ComText(*const u16);

impl Drop for ComText {
    fn drop(&mut self) {
        // SAFETY: the string was allocated by SysAllocString and is freed once, here.
        unsafe { SysFreeString(self.0) };
    }
}

/// `com wmi|sched`: ok, or `error 0x<hresult> q=init|create|connect`.
pub(crate) fn com(broker: Broker) -> Report {
    let _apartment = match Apartment::enter(COINIT_MULTITHREADED) {
        Ok(a) => a,
        Err(hr) => return Report::com(hr as u32, "init"),
    };
    let result = match broker {
        Broker::Wmi => wmi(),
        Broker::Sched => sched(),
    };
    match result {
        Ok(()) => Report::ok(None),
        Err((hr, step)) => Report::com(hr as u32, step),
    }
}

fn wmi() -> Result<(), (HRESULT, &'static str)> {
    let locator = create(&CLSID_WBEM_LOCATOR, &IID_IWBEM_LOCATOR).map_err(|hr| (hr, "create"))?;
    let name = zs(r"ROOT\CIMV2");
    // SAFETY: `name` is NUL-terminated; the copy is owned by the ComText below.
    let namespace = ComText(unsafe { SysAllocString(name.as_ptr()) });
    if namespace.0.is_null() {
        return Err((E_OUTOFMEMORY, "create"));
    }
    // SAFETY: the object was asked for IWbemLocator, whose table is WbemLocatorMethods.
    let connect_server = unsafe { locator.methods::<WbemLocatorMethods>() }.connect_server;
    let mut services: *mut c_void = null_mut();
    let none = std::ptr::null();
    // SAFETY: the locator is live; the namespace is a BSTR; the other strings and the context are null as the
    // method allows (the caller's own identity); `services` receives the connection.
    let hr = unsafe { connect_server(locator.0, namespace.0, none, none, none, 0, none, null_mut(), &mut services) };
    // Tested with `is_null` itself rather than its negation: code scanning did not take a negated test as a check.
    if hr >= 0 {
        if services.is_null() {
            // nothing was given back, so nothing is released
        } else {
            drop(Object(services));
        }
    }
    if hr < 0 {
        return Err((hr, "connect"));
    }
    Ok(())
}

fn sched() -> Result<(), (HRESULT, &'static str)> {
    let service = create(&CLSID_TASK_SCHEDULER, &IID_ITASK_SERVICE).map_err(|hr| (hr, "create"))?;
    // SAFETY: the object was asked for ITaskService, whose table is TaskServiceMethods.
    let connect = unsafe { service.methods::<TaskServiceMethods>() }.connect;
    let empty = VARIANT::default;
    // SAFETY: the service is live; four empty VARIANTs (VT_EMPTY) ask for the local computer and the caller's own
    // identity.
    let hr = unsafe { connect(service.0, empty(), empty(), empty(), empty()) };
    if hr < 0 {
        return Err((hr, "connect"));
    }
    Ok(())
}
