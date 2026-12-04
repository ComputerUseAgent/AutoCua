//! AutoCua SB on Windows: a second desktop for the agent, inside your own
//! Windows session, kept by the app itself.
//!
//! Shared with your main desktop: the same user, files, internet, installed apps
//! and clipboard. Its own: its windows, its focus and its picture. Nothing on it
//! moves your mouse or takes your keyboard, and nothing on it shows on your
//! screen. The taskbar strip is cropped out of every picture.
//!
//! RAM: the desktop object itself is a few MB of desktop heap. Only the apps
//! started on it use memory, the same as opening them on your main desktop.
//!
//! This file only makes the sandbox: the desktop, the apps on it, its pictures
//! and the thread that works there. What the controller's tools do on it
//! (typed text, keys, the scan, their orders, the pieces for the clicks) is
//! not in this file: it is in AutoCua/windows/controller/tool/sandbox_tools.rs,
//! which is taken in at the end of this file when the app's Rust module is
//! built.
//!
//! This file is a part of the app's one Rust module (AutoCua.agent_native, as
//! AutoCua.agent_native.cua_sandbox; lib.rs names the file, Windows only). It
//! was a program of its own until 2026-11-27: the app compiled it into
//! Win_CUA.exe in the temp folder and started that. An antivirus (Norton's
//! Behavior Shield, "IDP.Generic") took that new, unsigned program for a
//! threat the moment it started Notepad paused on the hidden desktop, and the
//! owner asked for no .exe at all. So nothing is built or started at run time
//! now: the code runs inside the app, and a program is started on the second
//! desktop as any program starts another, never paused.
//!
//! No crates of its own: the Rust standard library, Windows' own DLLs called by
//! hand, and pyo3 for the functions Python calls
//! (CUA_Sandbox/windows/service.py):
//!     start()          make the second desktop (once), give the picture's place
//!     shot()           one picture of it
//!     launch(command)  start a program on it
//!     order(line)      pass an order of the controller's tools on to it: this
//!                      file only carries it (see `Tools::order` in the tools'
//!                      file)
//!     stop()           end every app on it and let it go
//! One thread of the app lives on the second desktop and answers them one at a
//! time (device_loop): window messages, PrintWindow and UI Automation reach
//! that desktop's windows only from a thread that has joined it. The desktop
//! stays for as long as the app runs. When the app ends, however it ends,
//! Windows closes the job and every app on the second desktop ends with it.

#![allow(non_snake_case)] // the file keeps the name it has had from the start

use std::collections::HashSet;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict};

const DESKTOP: &str = "AutoCuaAgent"; // the second desktop, inside window station WinSta0

/// Any Windows handle: a window, a desktop, a process, a picture.
type Handle = *mut c_void;
/// What a step gives back: its result, or what went wrong, in words.
type Res<T> = Result<T, String>;

const GENERIC_ALL: u32 = 0x1000_0000;
const CREATE_UNICODE_ENVIRONMENT: u32 = 0x0000_0400;
const TOKEN_DUPLICATE: u32 = 0x0002;
const TOKEN_QUERY: u32 = 0x0008;
const STARTF_FORCEOFFFEEDBACK: u32 = 0x0000_0080;
const STARTF_USESHOWWINDOW: u32 = 0x0000_0001;
const SW_SHOWMAXIMIZED: u16 = 3;
const WM_NULL: u32 = 0x0000;
const SMTO_ABORTIFHUNG: u32 = 0x0002;
const STILL_ACTIVE: u32 = 259;
const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
const JOB_EXTENDED_LIMITS: i32 = 9;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const SPI_GETWORKAREA: u32 = 0x0030;
const GW_HWNDNEXT: u32 = 2;
const GWL_EXSTYLE: i32 = -20;
const WS_EX_LAYERED: isize = 0x0008_0000;
const LWA_ALPHA: u32 = 0x2;
const DWMWA_EXTENDED_FRAME_BOUNDS: u32 = 9;
const DWMWA_CLOAKED: u32 = 14;
const PW_RENDERFULLCONTENT: u32 = 0x2;
const SRCCOPY: u32 = 0x00CC_0020;
const DIB_RGB_COLORS: u32 = 0;
const DPI_PER_MONITOR_AWARE_V2: isize = -4;

// Windows' own structs, field for field as its headers lay them out.

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Point {
    x: i32,
    y: i32,
}

/// BITMAPINFO: the header, then room for three colour masks.
#[repr(C)]
#[allow(dead_code)]
struct BitmapInfo {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bit_count: u16,
    compression: u32,
    size_image: u32,
    x_pels_per_meter: i32,
    y_pels_per_meter: i32,
    clr_used: u32,
    clr_important: u32,
    colors: [u32; 3],
}

#[repr(C)]
#[allow(dead_code)]
struct StartupInfoW {
    cb: u32,
    reserved: *mut u16,
    desktop: *mut u16,
    title: *mut u16,
    x: u32,
    y: u32,
    x_size: u32,
    y_size: u32,
    x_count_chars: u32,
    y_count_chars: u32,
    fill_attribute: u32,
    flags: u32,
    show_window: u16,
    cb_reserved2: u16,
    reserved2: *mut u8,
    std_input: Handle,
    std_output: Handle,
    std_error: Handle,
}

#[repr(C)]
#[allow(dead_code)]
struct ProcessInformation {
    process: Handle,
    thread: Handle,
    process_id: u32,
    thread_id: u32,
}

#[repr(C)]
#[allow(dead_code)]
struct JobBasicLimits {
    per_process_user_time_limit: i64,
    per_job_user_time_limit: i64,
    limit_flags: u32,
    minimum_working_set_size: usize,
    maximum_working_set_size: usize,
    active_process_limit: u32,
    affinity: usize,
    priority_class: u32,
    scheduling_class: u32,
}

#[repr(C)]
#[allow(dead_code)]
struct JobExtendedLimits {
    basic: JobBasicLimits,
    io_info: [u64; 6],
    process_memory_limit: usize,
    job_memory_limit: usize,
    peak_process_memory_used: usize,
    peak_job_memory_used: usize,
}

#[link(name = "user32")]
extern "system" {
    fn CreateDesktopW(name: *const u16, device: *const u16, devmode: *mut c_void, flags: u32,
                      access: u32, security: *mut c_void) -> Handle;
    fn OpenDesktopW(name: *const u16, flags: u32, inherit: i32, access: u32) -> Handle;
    fn CloseDesktop(desk: Handle) -> i32;
    fn SetThreadDesktop(desk: Handle) -> i32;
    fn GetTopWindow(hwnd: Handle) -> Handle;
    fn GetWindow(hwnd: Handle, which: u32) -> Handle;
    fn FindWindowExW(parent: Handle, after: Handle, class: *const u16, title: *const u16) -> Handle;
    fn IsWindowVisible(hwnd: Handle) -> i32;
    fn IsIconic(hwnd: Handle) -> i32;
    fn GetWindowRect(hwnd: Handle, rect: *mut Rect) -> i32;
    fn GetWindowLongPtrW(hwnd: Handle, index: i32) -> isize;
    fn GetLayeredWindowAttributes(hwnd: Handle, key: *mut u32, alpha: *mut u8, flags: *mut u32) -> i32;
    fn GetClassNameW(hwnd: Handle, text: *mut u16, len: i32) -> i32;
    fn GetWindowTextW(hwnd: Handle, text: *mut u16, len: i32) -> i32;
    fn PrintWindow(hwnd: Handle, dc: Handle, flags: u32) -> i32;
    fn SendMessageTimeoutW(hwnd: Handle, msg: u32, wparam: usize, lparam: isize, flags: u32, timeout_ms: u32,
                           result: *mut usize) -> isize;
    fn PaintDesktop(dc: Handle) -> i32;
    fn GetDC(hwnd: Handle) -> Handle;
    fn ReleaseDC(hwnd: Handle, dc: Handle) -> i32;
    fn SystemParametersInfoW(action: u32, param: u32, value: *mut c_void, change: u32) -> i32;
    fn SetThreadDpiAwarenessContext(context: isize) -> isize;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(dc: Handle) -> Handle;
    fn CreateCompatibleBitmap(dc: Handle, w: i32, h: i32) -> Handle;
    fn CreateDIBSection(dc: Handle, info: *const BitmapInfo, usage: u32, bits: *mut *mut c_void,
                        section: Handle, offset: u32) -> Handle;
    fn SelectObject(dc: Handle, object: Handle) -> Handle;
    fn DeleteObject(object: Handle) -> i32;
    fn DeleteDC(dc: Handle) -> i32;
    fn BitBlt(dc: Handle, x: i32, y: i32, w: i32, h: i32, from: Handle, from_x: i32, from_y: i32,
              rop: u32) -> i32;
    fn SetWindowOrgEx(dc: Handle, x: i32, y: i32, old: *mut Point) -> i32;
    fn GdiFlush() -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateProcessW(app: *const u16, command: *mut u16, process_security: *mut c_void,
                      thread_security: *mut c_void, inherit: i32, flags: u32, environment: *mut c_void,
                      folder: *const u16, startup: *mut StartupInfoW, info: *mut ProcessInformation) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
    fn CreateJobObjectW(security: *mut c_void, name: *const u16) -> Handle;
    fn SetInformationJobObject(job: Handle, class: i32, info: *mut c_void, len: u32) -> i32;
    fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
    fn TerminateJobObject(job: Handle, code: u32) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn GetExitCodeProcess(process: Handle, code: *mut u32) -> i32;
    fn GetCurrentProcess() -> Handle;
}

#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(process: Handle, access: u32, token: *mut Handle) -> i32;
}

#[link(name = "userenv")]
extern "system" {
    fn CreateEnvironmentBlock(block: *mut *mut c_void, token: Handle, inherit: i32) -> i32;
    fn DestroyEnvironmentBlock(block: *mut c_void) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmGetWindowAttribute(hwnd: Handle, attribute: u32, value: *mut c_void, len: u32) -> i32;
}

// ---------------------------------------------------------------- small helpers

/// A Rust string as the UTF-16 text Windows takes, with its closing zero.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// `what`, then the text of the last Windows error.
fn last_error(what: &str) -> String {
    format!("{what}: {}", std::io::Error::last_os_error())
}

/// Text in quotes, for the reports.
fn quote(text: &str) -> String {
    format!("'{text}'")
}

// ---------------------------------------------------------------- the desktop

/// The second desktop, made on first use. A desktop is a Windows object
/// of its own: its own windows and focus, on the same session and user.
unsafe fn open_desktop(name: &str) -> Res<Handle> {
    let name = wide(name);
    let mut desk = OpenDesktopW(name.as_ptr(), 0, 0, GENERIC_ALL);
    if desk.is_null() {
        desk = CreateDesktopW(name.as_ptr(), null(), null_mut(), 0, GENERIC_ALL, null_mut());
    }
    if desk.is_null() {
        return Err(last_error("could not make the second desktop"));
    }
    Ok(desk)
}

/// A job that ends every process in it when the app ends, however it ends
/// (closed, Ctrl+C, a crash): nothing keeps running unseen.
unsafe fn kill_on_close_job() -> Res<Handle> {
    let job = CreateJobObjectW(null_mut(), null());
    let mut info: JobExtendedLimits = zeroed();
    info.basic.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    if job.is_null()
        || SetInformationJobObject(job, JOB_EXTENDED_LIMITS, &mut info as *mut JobExtendedLimits as *mut c_void,
                                   size_of::<JobExtendedLimits>() as u32) == 0
    {
        return Err(last_error("could not make the job that ends the apps"));
    }
    Ok(job)
}

/// The environment Explorer gives a program, not the app's own. An app
/// started from an editor carries the editor's settings, and one of
/// Cursor's (ELECTRON_RUN_AS_NODE) turns any Electron app into plain Node.
/// Null when Windows gives none.
unsafe fn fresh_environment() -> *mut c_void {
    let (mut token, mut block): (Handle, *mut c_void) = (null_mut(), null_mut());
    if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY | TOKEN_DUPLICATE, &mut token) == 0 {
        return null_mut();
    }
    let ok = CreateEnvironmentBlock(&mut block, token, 0);
    CloseHandle(token);
    if ok != 0 { block } else { null_mut() }
}

/// Jobs made for the programs that could not join the main one (Store apps).
/// Windows closes them when the app is gone, which ends what is in them.
static EXTRA_JOBS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// Start `command` with its windows on `desktop`, and put it in `job` right
/// after, so it ends with the sandbox. It is started as any program starts
/// another: not paused first (a program started paused, put in a job and
/// then let go is what an antivirus took for a threat, see the top of this
/// file).
///
/// A Store app cannot join the job: Windows has put it in a job of its own. A
/// new job made just for it sits inside that one and ends the app the same
/// way, and only that app. Without one, Paint and ChatGPT stayed running on
/// the second desktop after the sandbox had gone (seen).
///
/// The job is not named in the start-up attributes, though that would put the
/// program in it from its first moment. Tried and measured with Paint: Windows
/// then made its own job for the Store app INSIDE the sandbox's, the user's
/// own Paint, opened later on their desktop, joined that job, and stopping the
/// sandbox closed it too. Started plainly, the order is the other way round:
/// our job for the app sits inside Windows', and the user's copy stays
/// (measured both ways round).
///
/// `show`, when given, is how its first window shows (SW_SHOWMAXIMIZED), for
/// the programs that follow it. Gives back its process id.
unsafe fn start_on_desktop(command: &str, desktop: &str, job: Handle, show: Option<u16>) -> Res<u32> {
    let mut on_desktop = wide(&format!("WinSta0\\{desktop}"));
    let mut si: StartupInfoW = zeroed();
    si.cb = size_of::<StartupInfoW>() as u32;
    si.desktop = on_desktop.as_mut_ptr();
    si.flags = STARTF_FORCEOFFFEEDBACK; // no busy cursor on your screen
    if let Some(show) = show {
        si.flags |= STARTF_USESHOWWINDOW;
        si.show_window = show;
    }
    let mut pi: ProcessInformation = zeroed();
    let mut line = wide(command);
    let env = fresh_environment();
    let flags = if env.is_null() { 0 } else { CREATE_UNICODE_ENVIRONMENT };
    let ok = CreateProcessW(null(), line.as_mut_ptr(), null_mut(), null_mut(), 0, flags, env, null(), &mut si, &mut pi);
    let error = std::io::Error::last_os_error();
    if !env.is_null() {
        DestroyEnvironmentBlock(env);
    }
    if ok == 0 {
        return Err(error.to_string());
    }
    if AssignProcessToJobObject(job, pi.process) == 0 {
        let own = kill_on_close_job().unwrap_or(null_mut());
        if !own.is_null() && AssignProcessToJobObject(own, pi.process) != 0 {
            EXTRA_JOBS.lock().unwrap().push(own as usize);
        } else {
            eprintln!("{command} could not be put in a job: it will not end with the sandbox");
            if !own.is_null() {
                CloseHandle(own);
            }
        }
    }
    CloseHandle(pi.thread);
    CloseHandle(pi.process);
    Ok(pi.process_id)
}

unsafe fn process_state(pid: u32) -> String {
    let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if handle.is_null() {
        return "exited".to_string();
    }
    let mut code = 0u32;
    let ok = GetExitCodeProcess(handle, &mut code);
    CloseHandle(handle);
    if ok != 0 && code == STILL_ACTIVE { "still running".to_string() } else { format!("exited (code {code})") }
}

// ---------------------------------------------------------------- windows

const TASKBARS: [&str; 2] = ["Shell_TrayWnd", "Shell_SecondaryTrayWnd"];
const TASKBAR_CONTENT: &str = "Windows.UI.Composition.DesktopWindowContentBridge";

unsafe fn class_of(hwnd: Handle) -> String {
    let mut text = [0u16; 256];
    let len = GetClassNameW(hwnd, text.as_mut_ptr(), 256);
    String::from_utf16_lossy(&text[..len.clamp(0, 256) as usize])
}

unsafe fn title_of(hwnd: Handle) -> String {
    let mut text = [0u16; 256];
    let len = GetWindowTextW(hwnd, text.as_mut_ptr(), 256);
    String::from_utf16_lossy(&text[..len.clamp(0, 256) as usize])
}

/// On show: visible, not minimized, not hidden by DWM, not fully clear.
unsafe fn is_shown(hwnd: Handle) -> bool {
    if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
        return false;
    }
    // The Windows 11 taskbar draws with XAML, which only runs on the main
    // desktop: on the second desktop its window is there but empty (black).
    if TASKBARS.contains(&class_of(hwnd).as_str()) {
        let content = wide(TASKBAR_CONTENT);
        if FindWindowExW(hwnd, null_mut(), content.as_ptr(), null()).is_null() {
            return false;
        }
    }
    let mut cloaked = 0u32;
    if DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut c_void, 4) == 0 && cloaked != 0 {
        return false;
    }
    if GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_LAYERED != 0 {
        let (mut alpha, mut flags) = (0u8, 0u32);
        if GetLayeredWindowAttributes(hwnd, null_mut(), &mut alpha, &mut flags) != 0
            && flags & LWA_ALPHA != 0
            && alpha == 0
        {
            return false;
        }
    }
    let mut r = Rect::default();
    GetWindowRect(hwnd, &mut r) != 0 && r.right > r.left && r.bottom > r.top
}

// ---------------------------------------------------------------- the picture

fn bitmap_info(width: i32, height: i32) -> BitmapInfo {
    BitmapInfo {
        size: 40,
        width,
        height: -height, // top-down rows
        planes: 1,
        bit_count: 32,
        compression: 0,
        size_image: 0,
        x_pels_per_meter: 0,
        y_pels_per_meter: 0,
        clr_used: 0,
        clr_important: 0,
        colors: [0; 3],
    }
}

/// Top-level windows of this thread's desktop on show, top of the Z order first.
unsafe fn visible_windows() -> Vec<usize> {
    let mut found = Vec::new();
    let mut hwnd = GetTopWindow(null_mut());
    for _ in 0..5000 {
        if hwnd.is_null() {
            break;
        }
        if is_shown(hwnd) {
            found.push(hwnd as usize);
        }
        hwnd = GetWindow(hwnd, GW_HWNDNEXT);
    }
    found
}

/// Whether a window's thread answers within 200 ms. One that does not (a
/// hung app) is left out of the picture and the scan: PrintWindow waits
/// for that thread to paint, for good, and UI Automation waits out its own
/// timeouts on it (a scan took 114 s with one hung window there, measured).
unsafe fn answers(hwnd: Handle) -> bool {
    let mut answer = 0usize;
    SendMessageTimeoutW(hwnd, WM_NULL, 0, 0, SMTO_ABORTIFHUNG, 200, &mut answer) != 0
}

/// Ask Windows to paint one window into `canvas` at its place on screen.
/// PrintWindow works for a window nobody can see, which is every window here.
unsafe fn paint_window(canvas: Handle, screen: Handle, hwnd: Handle) {
    if !answers(hwnd) {
        return;
    }
    let mut r = Rect::default();
    if GetWindowRect(hwnd, &mut r) == 0 {
        return;
    }
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if !(0 < w && w <= 16384 && 0 < h && h <= 16384) {
        return;
    }
    let mut f = Rect::default(); // the visible frame, without the invisible resize borders
    if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut f as *mut Rect as *mut c_void,
                             size_of::<Rect>() as u32) != 0
    {
        f = r;
    }
    let dc = CreateCompatibleDC(screen);
    let bmp = CreateCompatibleBitmap(screen, w, h);
    let old = SelectObject(dc, bmp);
    if PrintWindow(hwnd, dc, PW_RENDERFULLCONTENT) != 0 || PrintWindow(hwnd, dc, 0) != 0 {
        BitBlt(canvas, f.left, f.top, f.right - f.left, f.bottom - f.top, dc, f.left - r.left, f.top - r.top,
               SRCCOPY);
    }
    SelectObject(dc, old);
    DeleteObject(bmp);
    DeleteDC(dc);
}

/// One picture of this thread's desktop, the part `frames` names: the
/// wallpaper, then every window on show from the bottom up. Gives back its
/// pixels, top row first, four bytes each (blue, green, red, unused).
unsafe fn capture(frames: &Frames) -> Res<Vec<u8>> {
    let screen = GetDC(null_mut());
    let canvas = CreateCompatibleDC(screen);
    let mut bits: *mut c_void = null_mut();
    let info = bitmap_info(frames.width, frames.height);
    let dib = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if dib.is_null() || bits.is_null() {
        DeleteDC(canvas);
        ReleaseDC(null_mut(), screen);
        return Err(format!("could not make a {}x{} picture", frames.width, frames.height));
    }
    let old = SelectObject(canvas, dib);
    SetWindowOrgEx(canvas, frames.x0, frames.y0, null_mut()); // draw in screen coordinates
    PaintDesktop(canvas);
    for &hwnd in visible_windows().iter().rev() {
        paint_window(canvas, screen, hwnd as Handle);
    }
    GdiFlush();
    let len = frames.width as usize * frames.height as usize * 4;
    let pixels = std::slice::from_raw_parts(bits as *const u8, len).to_vec();
    SelectObject(canvas, old);
    DeleteObject(dib);
    DeleteDC(canvas);
    ReleaseDC(null_mut(), screen);
    Ok(pixels)
}

/// The part of the screen every picture shows: the primary monitor without
/// the taskbar strip, in real pixels.
struct Frames {
    x0: i32,
    y0: i32,
    width: i32,
    height: i32,
}

// ---------------------------------------------------------------- an app's own window, and JSON text

/// A string as JSON text, quotes included.
fn json_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A window's frame as you see it, without the invisible resize borders.
unsafe fn frame_of(hwnd: Handle) -> Rect {
    let mut f = Rect::default();
    if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut f as *mut Rect as *mut c_void,
                             size_of::<Rect>() as u32) != 0
    {
        GetWindowRect(hwnd, &mut f);
    }
    f
}

/// An app's own window: titled and at least 100 by 100, as the agent's
/// open_app counts them, and not the desktop or a taskbar. While the second
/// desktop is new, Explorer's own windows come up there too, the desktop
/// ("Program Manager") and small untitled ones (seen): those are not.
unsafe fn is_app_window(hwnd: Handle) -> bool {
    let f = frame_of(hwnd);
    let shell = ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"];
    !title_of(hwnd).trim().is_empty() && f.right - f.left >= 100 && f.bottom - f.top >= 100
        && !shell.contains(&class_of(hwnd).as_str())
}

// ---------------------------------------------------------------- the device: the app's agent works here

/// Start a program on the second desktop for the agent, its window
/// maximized as the agent's open_app does, and wait up to 10 seconds for a
/// new app window there. As JSON: the pid, the new window's title (null when
/// none came), and whether the program ended with no window: a one-copy app
/// can hand its start to the copy on your desktop and quit.
unsafe fn device_open(command: &str, job: Handle) -> Res<String> {
    if command.is_empty() {
        return Err("no command line to start".to_string());
    }
    let before: HashSet<usize> = visible_windows().into_iter().collect();
    let pid = start_on_desktop(command, DESKTOP, job, Some(SW_SHOWMAXIMIZED))?;
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut window = None;
    while Instant::now() < deadline {
        let new = visible_windows().into_iter().find(|&hwnd| !before.contains(&hwnd) && is_app_window(hwnd as Handle));
        if let Some(hwnd) = new {
            thread::sleep(Duration::from_millis(300)); // its first paint
            window = Some(title_of(hwnd as Handle));
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    let exited = window.is_none() && process_state(pid) != "still running";
    let window = window.map(|title| json_text(&title)).unwrap_or_else(|| "null".to_string());
    Ok(format!("{{\"pid\":{pid},\"window\":{window},\"exited\":{exited}}}"))
}

/// What Python asks of the second desktop, and what comes back.
enum Ask {
    Shot,
    Launch(String),
    /// An order of the controller's tools (typed text, a key, the scan). It is
    /// not this file's: the tools' file takes it (`Tools::order`).
    Order(String),
}

enum Answer {
    Picture(Vec<u8>),
    Json(String),
}

type Reply = Res<Answer>;

/// The second desktop while it is up: the line to its thread, the picture's
/// place on the screen ([x0, y0, width, height]), and what to close at the end.
struct Device {
    asks: Sender<(Ask, Sender<Reply>)>,
    /// Set at stop: a request still waiting in the line is answered "stopped", not begun.
    stopping: Arc<AtomicBool>,
    screen: [i32; 4],
    desk: usize,
    job: usize,
    worker: thread::JoinHandle<()>,
}

/// The app's one second desktop: none until start(), none again after stop().
static DEVICE: Mutex<Option<Device>> = Mutex::new(None);

/// How long one request may take before Python is told it did not answer. A
/// program is given 10 seconds to show a window, and a tool's order (a scan
/// reads each new window a few times, a text is typed in pieces) ends well
/// inside this.
const ASK_TIMEOUT: Duration = Duration::from_secs(120);

const STOPPED: &str = "AutoCua SB's desktop has stopped";

/// The second desktop's own thread. It reads the picture's place while it is
/// still on your desktop (the screen without the taskbar strip, in real
/// pixels: the setting is this thread's alone, the app's other threads keep
/// theirs), joins the second desktop before it owns any window, and then
/// answers one request at a time until the line to it closes. `ready` is told
/// once, when it can answer, or why it cannot.
unsafe fn device_loop(desk: usize, job: usize, asked: Receiver<(Ask, Sender<Reply>)>, ready: Sender<Res<[i32; 4]>>,
                      stopping: Arc<AtomicBool>) {
    SetThreadDpiAwarenessContext(DPI_PER_MONITOR_AWARE_V2);
    let mut work = Rect::default();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut Rect as *mut c_void, 0);
    let frames = Frames { x0: work.left, y0: work.top, width: work.right - work.left, height: work.bottom - work.top };
    if frames.width <= 0 || frames.height <= 0 {
        let _ = ready.send(Err("could not read the size of the screen".to_string()));
        return;
    }
    if SetThreadDesktop(desk as Handle) == 0 {
        let _ = ready.send(Err(last_error("could not join the second desktop")));
        return;
    }
    // What the controller tools' orders keep between them: made here, on the thread that has joined the desktop.
    let mut tools = match Tools::new() {
        Ok(tools) => tools,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    if ready.send(Ok([frames.x0, frames.y0, frames.width, frames.height])).is_err() {
        return;
    }
    for (ask, tell) in asked {
        if stopping.load(Ordering::SeqCst) {
            let _ = tell.send(Err(STOPPED.to_string()));
            continue;
        }
        let reply = match ask {
            Ask::Shot => capture(&frames).map(Answer::Picture),
            Ask::Launch(command) => device_open(command.trim(), job as Handle).map(Answer::Json),
            Ask::Order(line) => tools
                .order(&line)
                .unwrap_or_else(|| {
                    let word = line.split_whitespace().next().unwrap_or("");
                    Err(format!("{} is no order of the second desktop", quote(word)))
                })
                .map(Answer::Json),
        };
        let _ = tell.send(reply); // nobody waits any more: the next one may
    }
}

/// End every app on a second desktop and let it go. Its thread ends with the
/// request it is on; the job and the desktop are closed once it has left. If
/// it has not after two seconds (a program it started is still coming up),
/// the apps are ended all the same and the two handles stay open for that
/// thread: Windows closes them with the app.
unsafe fn close_device(device: Device) {
    device.stopping.store(true, Ordering::SeqCst);
    drop(device.asks);
    let deadline = Instant::now() + Duration::from_secs(2);
    while !device.worker.is_finished() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(20));
    }
    for extra in EXTRA_JOBS.lock().unwrap().drain(..) {
        TerminateJobObject(extra as Handle, 0);
        CloseHandle(extra as Handle);
    }
    TerminateJobObject(device.job as Handle, 0);
    if device.worker.is_finished() {
        let _ = device.worker.join();
        CloseHandle(device.job as Handle);
        CloseDesktop(device.desk as Handle);
    }
}

/// The second desktop, made on first use: the desktop, the job that ends its
/// apps, its thread, and Explorer on it (the wallpaper and the desktop's own
/// windows). Gives back the picture's place on the screen.
unsafe fn start_device() -> Res<[i32; 4]> {
    let mut device = DEVICE.lock().map_err(|_| STOPPED.to_string())?;
    if let Some(up) = device.as_ref() {
        if !up.worker.is_finished() {
            return Ok(up.screen);
        }
    }
    if let Some(gone) = device.take() {
        close_device(gone); // its thread ended: clear what it left before a new one
    }
    let desk = open_desktop(DESKTOP)?;
    let job = match kill_on_close_job() {
        Ok(job) => job,
        Err(e) => {
            CloseDesktop(desk);
            return Err(e);
        }
    };
    let (asks, asked) = channel();
    let (ready, is_ready) = channel();
    let (on_desk, in_job) = (desk as usize, job as usize); // as plain numbers they can go to another thread
    let stopping = Arc::new(AtomicBool::new(false));
    let told = stopping.clone();
    let worker = thread::spawn(move || unsafe { device_loop(on_desk, in_job, asked, ready, told) });
    let screen = match is_ready.recv_timeout(Duration::from_secs(30)) {
        Ok(Ok(screen)) => Ok(screen),
        Ok(Err(e)) => Err(e),
        Err(_) => Err("the second desktop did not start".to_string()),
    };
    let up = Device { asks, stopping, screen: [0; 4], desk: on_desk, job: in_job, worker };
    let screen = match screen {
        Ok(screen) => screen,
        Err(e) => {
            close_device(up);
            return Err(e);
        }
    };
    let windir = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
    if let Err(e) = start_on_desktop(&format!("{windir}\\explorer.exe"), DESKTOP, job, None) {
        eprintln!("Explorer did not start on the second desktop: {e}");
    }
    *device = Some(Device { screen, ..up });
    Ok(screen)
}

// ---------------------------------------------------------------- what Python calls

fn failed(why: String) -> PyErr {
    PyRuntimeError::new_err(why)
}

/// One request to the second desktop's thread, and its answer. The wait is
/// outside the interpreter's lock, so the app's other threads go on.
fn ask(py: Python<'_>, what: Ask) -> PyResult<Answer> {
    let asks = DEVICE.lock().map_err(|_| failed(STOPPED.to_string()))?.as_ref().map(|up| up.asks.clone());
    let Some(asks) = asks else {
        return Err(failed("AutoCua SB's desktop is not started".to_string()));
    };
    py.detach(move || -> Reply {
        let (tell, told) = channel();
        asks.send((what, tell)).map_err(|_| STOPPED.to_string())?;
        match told.recv_timeout(ASK_TIMEOUT) {
            Ok(reply) => reply,
            Err(RecvTimeoutError::Timeout) => Err(format!("AutoCua SB's desktop did not answer in {} s", ASK_TIMEOUT.as_secs())),
            Err(RecvTimeoutError::Disconnected) => Err(STOPPED.to_string()),
        }
    })
    .map_err(failed)
}

#[pyfunction]
#[doc = "Make the second desktop, once: a later call finds it up. Gives back where its\n\
picture sits on the screen: {\"x0\", \"y0\", \"width\", \"height\"}, in real pixels."]
fn start(py: Python<'_>) -> PyResult<Bound<'_, PyDict>> {
    let [x0, y0, width, height] = py.detach(|| unsafe { start_device() }).map_err(failed)?;
    let screen = PyDict::new(py);
    screen.set_item("x0", x0)?;
    screen.set_item("y0", y0)?;
    screen.set_item("width", width)?;
    screen.set_item("height", height)?;
    Ok(screen)
}

#[pyfunction]
#[doc = "One picture of the second desktop: width x height pixels (see start), top row\n\
first, four bytes each: blue, green, red, unused."]
fn shot<'py>(py: Python<'py>) -> PyResult<Bound<'py, PyBytes>> {
    match ask(py, Ask::Shot)? {
        Answer::Picture(pixels) => Ok(PyBytes::new(py, &pixels)),
        Answer::Json(_) => Err(failed("the second desktop answered a picture with text".to_string())),
    }
}

/// An answer that is JSON text.
fn json_answer(answer: Answer) -> PyResult<String> {
    match answer {
        Answer::Json(text) => Ok(text),
        Answer::Picture(_) => Err(failed("the second desktop answered text with a picture".to_string())),
    }
}

#[pyfunction]
#[doc = "Start a program (a command line) on the second desktop, its window maximized,\n\
and wait up to 10 seconds for its window. As JSON text: {\"pid\", \"window\" (its\n\
title, or null), \"exited\" (it ended with no window)}."]
fn launch(py: Python<'_>, command: String) -> PyResult<String> {
    json_answer(ask(py, Ask::Launch(command))?)
}

#[pyfunction]
#[doc = "Pass one order of the controller's tools on to the second desktop's thread and\n\
give its answer, as text. The orders are not this file's (typed text, a key, the\n\
scan: see Tools::order in windows/controller/tool/sandbox_tools.rs)."]
fn order(py: Python<'_>, line: String) -> PyResult<String> {
    json_answer(ask(py, Ask::Order(line))?)
}

#[pyfunction]
#[doc = "Whether the second desktop is up."]
fn running() -> bool {
    DEVICE.lock().map(|device| device.as_ref().is_some_and(|up| !up.worker.is_finished())).unwrap_or(false)
}

#[pyfunction]
#[doc = "End every app on the second desktop and let it go. Nothing to do when it is not up."]
fn stop(py: Python<'_>) {
    py.detach(|| {
        let gone = DEVICE.lock().ok().and_then(|mut device| device.take());
        if let Some(gone) = gone {
            unsafe { close_device(gone) };
        }
    });
}

/// Fills the cua_sandbox part of the module with the functions above.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(start, m)?)?;
    m.add_function(wrap_pyfunction!(shot, m)?)?;
    m.add_function(wrap_pyfunction!(launch, m)?)?;
    m.add_function(wrap_pyfunction!(order, m)?)?;
    m.add_function(wrap_pyfunction!(running, m)?)?;
    m.add_function(wrap_pyfunction!(stop, m)?)?;
    Ok(())
}

// What the controller's tools do on the second desktop (typed text, keys, the scan, their orders and the
// pieces for the clicks) is not this file's. It is in the tools' own file, taken in here when the app's
// Rust module is built.
include!("../../windows/controller/tool/sandbox_tools.rs");
