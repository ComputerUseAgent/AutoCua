//! switch_app, a tool of the Windows computer-use agent: the app with that id
//! in the last <switch_app> sent to the model comes on top, and a minimized
//! one is restored. Nothing is opened or closed. The controller
//! (windows/controller/view.py) calls switch_app(id, agent_screen) here.
//!
//! The ids are the scanner's (switch_app_text in windows/tree/element.py), one
//! list for your screen (UIElementScanner._switch_ids) and one for the Agent screen
//! (AgentScreenScanner._switch_ids), read from there at each call.
//!
//! On your screen the window is brought to the foreground by the foreground
//! calls and their workarounds (bring_to_front). On the Agent screen it comes in
//! front on a thread of the agent's desktop, as a click brings a window
//! forward there (agent_screen_switch). The clicks keep their own copy of that in
//! Python (_agent_screen_bring_forward in windows/controller/service.py).

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyDict;

type Hwnd = *mut c_void;

/// The second desktop's name (DESKTOP in agent_screen/windows/Win_CUA.rs).
const AGENT_SCREEN_DESKTOP: &str = "AutoCuaAgent";
/// How long the app there is waited for, as for a click there.
const AGENT_SCREEN_LIMIT: Duration = Duration::from_secs(30);
const GENERIC_ALL: u32 = 0x1000_0000;
/// DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: real pixels, as the scan counts.
const PER_MONITOR_AWARE_V2: isize = -4;
const SW_RESTORE: i32 = 9;
const GW_HWNDNEXT: u32 = 2;
const GA_ROOTOWNER: u32 = 3;
const GWL_EXSTYLE: i32 = -20;
const WS_EX_TOPMOST: isize = 0x8;
const WS_EX_LAYERED: isize = 0x8_0000;
const WS_EX_NOACTIVATE: isize = 0x0800_0000;
const LWA_ALPHA: u32 = 2;
const DWMWA_EXTENDED_FRAME_BOUNDS: u32 = 9;
const DWMWA_CLOAKED: u32 = 14;
/// SetWindowPos keeps the window's size and place, does not make it active,
/// and does not wait for its app.
const KEEP: u32 = 0x0001 | 0x0002 | 0x0010 | 0x4000;
const HWND_TOPMOST: isize = -1;
const HWND_NOTOPMOST: isize = -2;
const VK_MENU: u8 = 0x12;
const KEYEVENTF_KEYUP: u32 = 2;

#[repr(C)]
#[derive(Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

/// GUITHREADINFO: where a thread's windows have the focus, the mouse or an
/// open menu.
#[repr(C)]
#[allow(dead_code)]
struct GuiThreadInfo {
    size: u32,
    flags: u32,
    active: Hwnd,
    focus: Hwnd,
    capture: Hwnd,
    menu_owner: Hwnd,
    move_size: Hwnd,
    caret: Hwnd,
    caret_box: Rect,
}

#[link(name = "user32")]
extern "system" {
    fn OpenDesktopW(name: *const u16, flags: u32, inherit: i32, access: u32) -> Hwnd;
    fn CloseDesktop(desk: Hwnd) -> i32;
    fn SetThreadDesktop(desk: Hwnd) -> i32;
    fn SetThreadDpiAwarenessContext(context: isize) -> isize;
    fn GetTopWindow(hwnd: Hwnd) -> Hwnd;
    fn GetWindow(hwnd: Hwnd, which: u32) -> Hwnd;
    fn GetAncestor(hwnd: Hwnd, which: u32) -> Hwnd;
    fn FindWindowExW(parent: Hwnd, after: Hwnd, class: *const u16, title: *const u16) -> Hwnd;
    fn IsWindow(hwnd: Hwnd) -> i32;
    fn IsWindowVisible(hwnd: Hwnd) -> i32;
    fn IsIconic(hwnd: Hwnd) -> i32;
    fn GetWindowRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
    fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
    fn GetLayeredWindowAttributes(hwnd: Hwnd, key: *mut u32, alpha: *mut u8, flags: *mut u32) -> i32;
    fn GetClassNameW(hwnd: Hwnd, text: *mut u16, len: i32) -> i32;
    fn GetWindowTextW(hwnd: Hwnd, text: *mut u16, len: i32) -> i32;
    fn GetWindowThreadProcessId(hwnd: Hwnd, pid: *mut u32) -> u32;
    fn GetGUIThreadInfo(thread: u32, info: *mut GuiThreadInfo) -> i32;
    fn AttachThreadInput(from: u32, to: u32, attach: i32) -> i32;
    fn SetActiveWindow(hwnd: Hwnd) -> Hwnd;
    fn SetWindowPos(hwnd: Hwnd, after: Hwnd, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    fn ShowWindow(hwnd: Hwnd, how: i32) -> i32;
    fn ShowWindowAsync(hwnd: Hwnd, how: i32) -> i32;
    fn GetForegroundWindow() -> Hwnd;
    fn SetForegroundWindow(hwnd: Hwnd) -> i32;
    fn BringWindowToTop(hwnd: Hwnd) -> i32;
    fn SwitchToThisWindow(hwnd: Hwnd, alt_tab: i32);
    fn keybd_event(key: u8, scan: u8, flags: u32, extra: usize);
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThreadId() -> u32;
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmGetWindowAttribute(hwnd: Hwnd, attribute: u32, value: *mut c_void, len: u32) -> i32;
}

// ---------------------------------------------------------------- the tool

/// switch_app {"id": 2}: the window with that id in <switch_app> on top, in
/// Agent screen when `agent_screen` is true, else on your screen. Gives the tool's
/// reply: status, action, id, app (the window's title, once it is found) and
/// message.
#[pyfunction]
#[pyo3(pass_module)]
fn switch_app<'py>(
    m: &Bound<'py, PyModule>,
    app_id: &Bound<'py, PyAny>,
    agent_screen: bool,
) -> PyResult<Bound<'py, PyDict>> {
    let py = m.py();
    let scanner = if agent_screen { "AgentScreenScanner" } else { "UIElementScanner" };
    let listed = py.import("AutoCua.windows.tree.element")?.getattr(scanner)?.getattr("_switch_ids")?;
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
    let hwnd = found.extract::<isize>()? as Hwnd;
    if unsafe { IsWindow(hwnd) } == 0 {
        return reply(py, "error", app_id, None, format!("App [{app_id}] of <switch_app> has been closed."));
    }
    let title = window_title(hwnd).trim().to_string();
    let hwnd = hwnd as usize; // a number goes to another thread, a pointer does not
    let on_top = if agent_screen {
        match py.detach(move || on_second_desktop(move |gave_up| agent_screen_switch(hwnd as Hwnd, gave_up))) {
            Ok(on_top) => on_top,
            Err(why) => return reply(py, "error", app_id, Some(&title), why),
        }
    } else {
        py.detach(move || bring_to_front(hwnd as Hwnd))
    };
    if !on_top {
        return reply(py, "error", app_id, Some(&title), format!("'{title}' did not come on top."));
    }
    py.detach(|| thread::sleep(Duration::from_millis(500))); // it has drawn itself in front by the next look
    m.getattr("logger")?.call_method1("info", (format!("switch_app: [{app_id}] '{title}' is on top"),))?;
    reply(py, "success", app_id, Some(&title), format!("'{title}' is on top now."))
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

// ---------------------------------------------------------------- your screen

/// switch_app on your screen: the window is restored if it is minimized and
/// brought to the foreground. Restore only, no maximize: an open window has a
/// size its user chose. Windows lets a program that is not in front change
/// the foreground only in some cases, so the known ways are tried in turn,
/// with a look after each. Gives whether the window is in front.
fn bring_to_front(hwnd: Hwnd) -> bool {
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd);
    }
    if reached(hwnd) {
        return true;
    }
    // An ALT keypress lifts the foreground lock.
    unsafe {
        keybd_event(VK_MENU, 0, 0, 0);
        SetForegroundWindow(hwnd);
        keybd_event(VK_MENU, 0, KEYEVENTF_KEYUP, 0);
    }
    if reached(hwnd) {
        return true;
    }
    // The input of the thread in front, joined for the moment.
    unsafe {
        let front = GetForegroundWindow();
        let theirs = if front.is_null() { 0 } else { GetWindowThreadProcessId(front, null_mut()) };
        let me = GetCurrentThreadId();
        let attached = theirs != 0 && theirs != me && AttachThreadInput(me, theirs, 1) != 0;
        if BringWindowToTop(hwnd) != 0 {
            SetForegroundWindow(hwnd);
        }
        if attached {
            AttachThreadInput(me, theirs, 0);
        }
    }
    if reached(hwnd) {
        return true;
    }
    // Last, as Alt+Tab switches.
    unsafe { SwitchToThisWindow(hwnd, 1) };
    if reached(hwnd) {
        return true;
    }
    // Another window of the same app took the front (UWP frames and apps with
    // several windows do this): the app is in front all the same.
    let now = unsafe { GetForegroundWindow() };
    !now.is_null() && now != hwnd && process_of(now) == process_of(hwnd)
}

/// Whether the window is in front, looked at a moment after the call before.
fn reached(hwnd: Hwnd) -> bool {
    thread::sleep(Duration::from_millis(150));
    unsafe { GetForegroundWindow() == hwnd }
}

fn process_of(hwnd: Hwnd) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid
}

// ---------------------------------------------------------------- Agent screen

/// Runs work on a thread of its own that has joined the agent's desktop, and
/// gives what it gives: a window takes messages only from a thread of its
/// own desktop (_on_second_desktop in windows/controller/service.py does the
/// same for the clicks). When the app there does not answer within AGENT_SCREEN_LIMIT,
/// the thread is told it was given up, so it does nothing more, and it keeps
/// the desktop's handle.
fn on_second_desktop<T: Send + 'static>(
    work: impl FnOnce(&AtomicBool) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let name = wide(AGENT_SCREEN_DESKTOP);
    let desk = unsafe { OpenDesktopW(name.as_ptr(), 0, 0, GENERIC_ALL) } as usize;
    if desk == 0 {
        return Err("the second desktop is not there".into());
    }
    let gave_up = Arc::new(AtomicBool::new(false));
    let told = gave_up.clone();
    let (tell, answer) = mpsc::channel();
    let started = thread::Builder::new().name("autocua-sb".into()).spawn(move || {
        unsafe { SetThreadDpiAwarenessContext(PER_MONITOR_AWARE_V2) }; // counts in real pixels, as the scan does
        let done = if unsafe { SetThreadDesktop(desk as Hwnd) } == 0 {
            Err(format!("the second desktop could not be joined: {}", std::io::Error::last_os_error()))
        } else {
            work(&told)
        };
        let _ = tell.send(done);
    });
    let worker = match started {
        Ok(worker) => worker,
        Err(e) => {
            unsafe { CloseDesktop(desk as Hwnd) };
            return Err(format!("the second desktop could not be joined: {e}"));
        }
    };
    let done = match answer.recv_timeout(AGENT_SCREEN_LIMIT) {
        Ok(done) => done,
        Err(RecvTimeoutError::Timeout) => {
            gave_up.store(true, Ordering::SeqCst); // what it has not done yet, it must not do later
            return Err("the app there did not answer in time".into());
        }
        Err(RecvTimeoutError::Disconnected) => Err("the second desktop's thread stopped".into()),
    };
    let _ = worker.join();
    // Windows lets the desktop go a moment after its last thread has ended.
    agent_screen_wait(0.2, || unsafe { CloseDesktop(desk as Hwnd) } != 0);
    done
}

/// switch_app on the Agent screen, on a thread of the agent's desktop: a minimized
/// window is restored, then it comes in front as a click brings a window
/// forward there (agent_screen_bring_forward). Gives whether it is the app window in
/// front now.
fn agent_screen_switch(hwnd: Hwnd, gave_up: &AtomicBool) -> Result<bool, String> {
    if unsafe { IsIconic(hwnd) } != 0 {
        unsafe { ShowWindowAsync(hwnd, SW_RESTORE) }; // posted: a hung app does not hold this up
        agent_screen_wait(2.0, || agent_screen_windows().contains(&hwnd)); // restored and on show
    }
    agent_screen_bring_forward(hwnd, gave_up)?;
    // Just restored, it came in front a moment after it was first looked at (measured): so it is looked for.
    Ok(agent_screen_wait(1.0, || agent_screen_windows().into_iter().find(|&each| agent_screen_is_app_window(each)) == Some(hwnd)))
}

/// What a click does to the window it lands in: that window becomes the one
/// its app works in, and it comes in front of the others, with the window
/// that owns it. On a desktop nobody sees, Windows has no window "in front" to
/// hand that to, and the usual calls change nothing there
/// (SetForegroundWindow, BringWindowToTop, SetWindowPos to the top: all
/// measured). What does work: the window is made "always on top" and plain
/// again, which leaves it in front of the plain windows. The app is not
/// waited for (a hung one held the same call without that flag for 22 s,
/// measured).
fn agent_screen_bring_forward(top: Hwnd, gave_up: &AtomicBool) -> Result<(), String> {
    if style(top) & WS_EX_NOACTIVATE != 0 {
        return Ok(()); // a drop-down list, a tool tip: none of those comes forward
    }
    // An app with several windows works in one of them at a time.
    unsafe {
        let (me, theirs) = (GetCurrentThreadId(), GetWindowThreadProcessId(top, null_mut()));
        let mut info: GuiThreadInfo = std::mem::zeroed();
        info.size = std::mem::size_of::<GuiThreadInfo>() as u32;
        if theirs != 0
            && GetGUIThreadInfo(theirs, &mut info) != 0
            && info.active != top
            && AttachThreadInput(me, theirs, 1) != 0
        {
            SetActiveWindow(top); // this waits for the app, with no limit of its own
            AttachThreadInput(me, theirs, 0);
            if gave_up.load(Ordering::SeqCst) {
                return Err("switch_app was given up".into());
            }
        }
    }
    let plain = |hwnd: Hwnd| style(hwnd) & WS_EX_TOPMOST == 0;
    if !plain(top) || agent_screen_windows().into_iter().find(|&hwnd| plain(hwnd)) == Some(top) {
        return Ok(()); // it is in front already
    }
    let owner = unsafe { GetAncestor(top, GA_ROOTOWNER) }; // the window that owns it, at the root
    for hwnd in [owner, top] {
        if !hwnd.is_null() && plain(hwnd) && (hwnd == top || owner != top) {
            unsafe {
                SetWindowPos(hwnd, HWND_TOPMOST as Hwnd, 0, 0, 0, 0, KEEP); // always on top
                SetWindowPos(hwnd, HWND_NOTOPMOST as Hwnd, 0, 0, 0, 0, KEEP); // plain again
            }
        }
    }
    Ok(())
}

/// The top-level windows of this thread's desktop that are on show, the one
/// in front first, as the Agent screen's picture counts them (is_shown in
/// agent_screen/windows/Win_CUA.rs): visible, not minimized, not hidden by
/// Windows itself, not fully clear, of some size, and no empty taskbar. The
/// Windows 11 taskbar draws with XAML, which runs on the main desktop only: on
/// the second its window is there, but black.
fn agent_screen_windows() -> Vec<Hwnd> {
    let bridge = wide("Windows.UI.Composition.DesktopWindowContentBridge");
    let mut found = Vec::new();
    let mut hwnd = unsafe { GetTopWindow(null_mut()) };
    for _ in 0..5000 {
        if hwnd.is_null() {
            break;
        }
        if on_show(hwnd, &bridge) {
            found.push(hwnd);
        }
        hwnd = unsafe { GetWindow(hwnd, GW_HWNDNEXT) }; // the next one down
    }
    found
}

fn on_show(hwnd: Hwnd, bridge: &[u16]) -> bool {
    let (mut cloaked, mut alpha, mut flags, mut frame) = (0u32, 0u8, 0u32, Rect::default());
    unsafe {
        let hidden = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut c_void, 4) == 0
            && cloaked != 0;
        let clear = style(hwnd) & WS_EX_LAYERED != 0
            && GetLayeredWindowAttributes(hwnd, null_mut(), &mut alpha, &mut flags) != 0
            && flags & LWA_ALPHA != 0
            && alpha == 0;
        let empty = matches!(window_class(hwnd).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
            && FindWindowExW(hwnd, null_mut(), bridge.as_ptr(), null()).is_null();
        let sized = GetWindowRect(hwnd, &mut frame) != 0 && frame.right > frame.left && frame.bottom > frame.top;
        IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 && !hidden && !clear && !empty && sized
    }
}

/// An app's own window: titled and at least 100 by 100, and not the desktop
/// or a taskbar. Explorer's own windows come up on a new desktop too: those
/// are not.
fn agent_screen_is_app_window(hwnd: Hwnd) -> bool {
    let mut frame = Rect::default();
    unsafe {
        // The frame as it is drawn, without the resize borders nobody sees.
        let size = std::mem::size_of::<Rect>() as u32;
        if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut frame as *mut Rect as *mut c_void, size) != 0 {
            GetWindowRect(hwnd, &mut frame);
        }
    }
    !window_title(hwnd).trim().is_empty()
        && frame.right - frame.left >= 100
        && frame.bottom - frame.top >= 100
        && !matches!(window_class(hwnd).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

/// Waits until met() says yes, looking every few milliseconds. False when it
/// has not in time.
fn agent_screen_wait(seconds: f64, mut met: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs_f64(seconds);
    while !met() {
        if Instant::now() >= end {
            return false;
        }
        thread::sleep(Duration::from_millis(5));
    }
    true
}

// ---------------------------------------------------------------- small helpers

/// A Rust string as the UTF-16 text Windows takes, with its closing zero.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn window_title(hwnd: Hwnd) -> String {
    let mut text = [0u16; 512];
    let len = unsafe { GetWindowTextW(hwnd, text.as_mut_ptr(), text.len() as i32) };
    String::from_utf16_lossy(&text[..len.clamp(0, 511) as usize])
}

fn window_class(hwnd: Hwnd) -> String {
    let mut text = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, text.as_mut_ptr(), text.len() as i32) };
    String::from_utf16_lossy(&text[..len.clamp(0, 255) as usize])
}

/// A window's extended style.
fn style(hwnd: Hwnd) -> isize {
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) }
}

/// Fills AutoCua.agent_native.windows.controller.tool.switch_app.service:
/// switch_app, and a logger named after the module.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let logger = m.py().import("logging")?.call_method1("getLogger", (m.name()?,))?;
    m.add("logger", logger)?;
    m.add_function(wrap_pyfunction!(switch_app, m)?)
}
