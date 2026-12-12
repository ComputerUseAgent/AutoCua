//! switch_app: the Mac's `switch_app` tool on your screen (mac/controller/view.py
//! calls it). The app with that id in the last <switch_app> sent to the model
//! comes in front; a hidden one is shown first. Nothing is opened or closed.
//!
//! The ids are the scanner's (switch_app_text in mac/tree/element.py): the
//! apps with a window on the screen, front to back, by process id, in
//! UIElementScanner._switch_ids, read from there at each call. On the Agent
//! screen the controller brings the app's window on top itself
//! (switch_app_on_agent_screen in mac/controller/service.py): there the app
//! must not become the front app.
//!
//! The app is made the front app as the scan makes the app of the top window
//! the front one (prepare_scan in element.py): AppKit's activateWithOptions:.
//! When it is not the front app half a second later, the window server is
//! asked directly (SkyLight's _SLPSSetFrontProcessWithOptions). AppKit,
//! SkyLight and ApplicationServices are loaded when the tool is used, and
//! their functions are found by name then, as screenshot.rs does: this
//! extension is also loaded by programs that never switch an app.

use std::ffi::{c_char, c_void, CStr};
use std::mem::transmute;
use std::thread;
use std::time::{Duration, Instant};

use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyDict;

/// The name the tool's log lines go under.
const LOGGER: &str = "AutoCua.mac.controller.tool.switch_app";
/// NSApplicationActivateIgnoringOtherApps, as the scan activates the top app.
const ACTIVATE_IGNORING_OTHER_APPS: usize = 1 << 1;
/// kCPSUserGenerated: the front app changed as by the person.
const CPS_USER_GENERATED: u32 = 0x200;
/// How long one way of bringing the app in front is given before the next.
const LOOK: Duration = Duration::from_millis(500);

type Id = *mut c_void;
type Sel = *const c_void;

/// A ProcessSerialNumber, how the window server names a running app.
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Psn {
    high: u32,
    low: u32,
}

#[link(name = "objc")]
extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_msgSend();
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
}

extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}

const RTLD_LAZY: i32 = 1;

macro_rules! text {
    ($text:literal) => {
        concat!($text, "\0").as_ptr().cast::<c_char>()
    };
}

/// A function of a framework, found by name; None when the framework or the
/// name is not there.
unsafe fn function(framework: *const c_char, name: *const c_char) -> Option<*mut c_void> {
    let handle = dlopen(framework, RTLD_LAZY);
    if handle.is_null() {
        return None;
    }
    let found = dlsym(handle, name);
    (!found.is_null()).then_some(found)
}

/// The running app with this process id (NSRunningApplication), or null.
/// Called inside an autorelease pool.
unsafe fn running_app(pid: i32) -> Id {
    dlopen(text!("/System/Library/Frameworks/AppKit.framework/AppKit"), RTLD_LAZY);
    let class = objc_getClass(text!("NSRunningApplication"));
    if class.is_null() {
        return std::ptr::null_mut();
    }
    let with_pid: unsafe extern "C" fn(Id, Sel, i32) -> Id = transmute(objc_msgSend as unsafe extern "C" fn());
    with_pid(class, sel_registerName(text!("runningApplicationWithProcessIdentifier:")), pid)
}

/// A yes-or-no message to an object (isTerminated, isHidden, unhide).
unsafe fn ask(object: Id, selector: *const c_char) -> bool {
    let send: unsafe extern "C" fn(Id, Sel) -> u8 = transmute(objc_msgSend as unsafe extern "C" fn());
    send(object, sel_registerName(selector)) != 0
}

/// Whether the app still runs, and its name.
fn app_state(pid: i32) -> (bool, String) {
    unsafe {
        let pool = objc_autoreleasePoolPush();
        let app = running_app(pid);
        let state = if app.is_null() || ask(app, text!("isTerminated")) {
            (false, String::new())
        } else {
            let object: unsafe extern "C" fn(Id, Sel) -> Id = transmute(objc_msgSend as unsafe extern "C" fn());
            let utf8: unsafe extern "C" fn(Id, Sel) -> *const c_char = transmute(objc_msgSend as unsafe extern "C" fn());
            let name = object(app, sel_registerName(text!("localizedName")));
            let name = if name.is_null() { std::ptr::null() } else { utf8(name, sel_registerName(text!("UTF8String"))) };
            let name = if name.is_null() { String::new() } else { CStr::from_ptr(name).to_string_lossy().into_owned() };
            (true, name)
        };
        objc_autoreleasePoolPop(pool);
        state
    }
}

/// The process id of the front app, as the window server tells it.
fn front_pid() -> Option<i32> {
    unsafe {
        let front = function(text!("/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight"),
                             text!("_SLPSGetFrontProcess"))?;
        let pid_of = function(text!("/System/Library/Frameworks/ApplicationServices.framework/ApplicationServices"),
                              text!("GetProcessPID"))?;
        let front: unsafe extern "C" fn(*mut Psn) -> i32 = transmute(front);
        let pid_of: unsafe extern "C" fn(*const Psn, *mut i32) -> i32 = transmute(pid_of);
        let mut psn = Psn::default();
        let mut pid = 0;
        (front(&mut psn) == 0 && pid_of(&psn, &mut pid) == 0).then_some(pid)
    }
}

/// Whether the app becomes the front app within LOOK.
fn reached(pid: i32) -> bool {
    let late = Instant::now() + LOOK;
    loop {
        if front_pid() == Some(pid) {
            return true;
        }
        if Instant::now() >= late {
            return false;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// The app in front: shown when it is hidden, activated by AppKit, and when
/// that does not make it the front app, made so by the window server. Gives
/// whether it is the front app.
fn bring_to_front(pid: i32) -> bool {
    unsafe {
        let pool = objc_autoreleasePoolPush();
        let app = running_app(pid);
        if !app.is_null() {
            if ask(app, text!("isHidden")) {
                ask(app, text!("unhide"));
            }
            let activate: unsafe extern "C" fn(Id, Sel, usize) -> u8 = transmute(objc_msgSend as unsafe extern "C" fn());
            activate(app, sel_registerName(text!("activateWithOptions:")), ACTIVATE_IGNORING_OTHER_APPS);
        }
        objc_autoreleasePoolPop(pool);
    }
    if reached(pid) {
        return true;
    }
    unsafe {
        let psn_of = function(text!("/System/Library/Frameworks/ApplicationServices.framework/ApplicationServices"),
                              text!("GetProcessForPID"));
        let set_front = function(text!("/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight"),
                                 text!("_SLPSSetFrontProcessWithOptions"));
        if let (Some(psn_of), Some(set_front)) = (psn_of, set_front) {
            let psn_of: unsafe extern "C" fn(i32, *mut Psn) -> i32 = transmute(psn_of);
            let set_front: unsafe extern "C" fn(*const Psn, u32, u32) -> i32 = transmute(set_front);
            let mut psn = Psn::default();
            if psn_of(pid, &mut psn) == 0 {
                set_front(&psn, 0, CPS_USER_GENERATED);
            }
        }
    }
    reached(pid)
}

// ---------------------------------------------------------------- the tool

/// switch_app {"id": 2}: the app with that id in <switch_app> in front, on
/// your screen. Gives the tool's reply: status, action, id, app (its name,
/// once it is found) and message.
#[pyfunction]
fn switch_app<'py>(py: Python<'py>, app_id: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyDict>> {
    let listed = py.import("AutoCua.mac.tree.element")?.getattr("UIElementScanner")?.getattr("_switch_ids")?;
    // The id as Python's int() reads it: 2, "2" and 2.0 are the same id, "x" is none.
    let found = match py.import("builtins")?.getattr("int")?.call1((app_id,)) {
        Ok(number) => listed.call_method1("get", (number,))?,
        Err(e) if e.is_instance_of::<PyTypeError>(py) || e.is_instance_of::<PyValueError>(py) => py.None().into_bound(py),
        Err(e) => return Err(e),
    };
    if found.is_none() {
        let have = listed
            .try_iter()?
            .map(|number| Ok(format!("[{}]", number?)))
            .collect::<PyResult<Vec<String>>>()?;
        let have = if have.is_empty() { "none".to_string() } else { have.join(", ") };
        return reply(py, "error", app_id, None, format!(
            "No app has id {app_id} in <switch_app> (its ids now: {have}). The selected one is on top already."));
    }
    let pid = found.extract::<i32>()?;
    let (alive, name) = py.detach(move || app_state(pid));
    if !alive {
        return reply(py, "error", app_id, None, format!("App [{app_id}] of <switch_app> has been closed."));
    }
    if !py.detach(move || bring_to_front(pid)) {
        return reply(py, "error", app_id, Some(&name), format!("'{name}' did not come on top."));
    }
    py.detach(|| thread::sleep(Duration::from_millis(500))); // it has drawn itself in front by the next look
    py.import("logging")?
        .call_method1("getLogger", (LOGGER,))?
        .call_method1("info", (format!("switch_app: [{app_id}] '{name}' is on top"),))?;
    reply(py, "success", app_id, Some(&name), format!("'{name}' is on top now."))
}

/// The tool's reply.
fn reply<'py>(
    py: Python<'py>,
    status: &str,
    app_id: &Bound<'py, PyAny>,
    app: Option<&str>,
    message: String,
) -> PyResult<Bound<'py, PyDict>> {
    let reply = PyDict::new(py);
    reply.set_item("status", status)?;
    reply.set_item("action", "switch_app")?;
    reply.set_item("id", app_id)?;
    if let Some(app) = app {
        reply.set_item("app", app)?;
    }
    reply.set_item("message", message)?;
    Ok(reply)
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(switch_app, m)?)
}
