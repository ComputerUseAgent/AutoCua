//! Agent screen on Windows: a second desktop for the agent, inside your own
//! Windows session, kept by the app itself.
//!
//! Shared with your main desktop: the same user, files, internet, installed apps
//! and clipboard. Its own: its windows, its focus and its picture. Nothing on it
//! moves your mouse or takes your keyboard, and nothing on it shows on your
//! screen. The taskbar strip is cropped out of every picture.
//!
//! RAM: the desktop object itself is a few MB of desktop heap. Only the apps
//! started on it use memory, the same as opening them on your main desktop,
//! and its wallpaper: the picture once for each monitor, at the monitor's size
//! (16 MB for a monitor of 2560 x 1600).
//!
//! This file only makes the Agent screen: the desktop, the apps on it, its pictures
//! and the thread that works there. What the controller's tools do on it (the
//! clicks, typed text, keys, the scan) is not in this file: each tool does it
//! in its own file under AutoCua/windows (controller/service.py,
//! controller/hotkey/service.py, tree/element.py), from a thread of its own
//! that joins the second desktop.
//!
//! This file is a part of the app's one Rust module (AutoCua.agent_native, as
//! AutoCua.agent_native.agent_screen; lib.rs names the file, Windows only). It
//! was a program of its own until 2026-11-27: the app compiled it into
//! Win_CUA.exe in the temp folder and started that. An antivirus (Norton's
//! Behavior Shield, "IDP.Generic") took that new, unsigned program for a
//! threat the moment it started Notepad paused on the hidden desktop, and the
//! owner asked for no .exe at all. So nothing is built or started at run time
//! now: the code runs inside the app, and a program is started on the second
//! desktop as any program starts another, never paused.
//!
//! No crates of its own: the Rust standard library, Windows' own DLLs called by
//! hand, the module's image crate to read the wallpaper's JPEG, and pyo3 for
//! the functions Python calls (agent_screen/windows/service.py):
//!     start()          make the second desktop (once), give the picture's place
//!     wallpaper(file)  show a picture as its wallpaper, in place of your own
//!     shot()           one picture of it
//!     launch(command)  start a program on it
//!     run(command, folder)
//!                      run a PowerShell command on it and give its output
//!                      (the shell tool on the Agent screen)
//!     stop()           end every app on it and let it go
//! One thread of the app lives on the second desktop and answers them one at a
//! time (device_loop): PrintWindow reaches that desktop's windows only from a
//! thread that has joined it. The desktop
//! stays for as long as the app runs. When the app ends, however it ends,
//! Windows closes the job and every app on the second desktop ends with it.

#![allow(non_snake_case)] // the file keeps the name it has had from the start

use std::collections::HashSet;
use std::ffi::c_void;
use std::fs::File;
use std::io::Read;
use std::mem::{size_of, zeroed};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat};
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
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const TOKEN_DUPLICATE: u32 = 0x0002;
const TOKEN_QUERY: u32 = 0x0008;
const STARTF_FORCEOFFFEEDBACK: u32 = 0x0000_0080;
const STARTF_USESHOWWINDOW: u32 = 0x0000_0001;
const STARTF_USESTDHANDLES: u32 = 0x0000_0100;
const HANDLE_FLAG_INHERIT: u32 = 0x0000_0001;
const WAIT_OBJECT_0: u32 = 0;
const SW_SHOWMAXIMIZED: u16 = 3;
const SW_HIDE: i32 = 0;
const WM_NULL: u32 = 0x0000;
const SMTO_ABORTIFHUNG: u32 = 0x0002;
const STILL_ACTIVE: u32 = 259;
const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
const JOB_EXTENDED_LIMITS: i32 = 9;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const PROCESS_SET_QUOTA: u32 = 0x0100;
const PROCESS_TERMINATE: u32 = 0x0001;
const ERROR_INSUFFICIENT_BUFFER: i32 = 122;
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
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_QUIT: u32 = 0x0012;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_MOUSEACTIVATE: u32 = 0x0021;
const WM_TIMER: u32 = 0x0113;
const WM_PRINTCLIENT: u32 = 0x0318;
const MA_NOACTIVATE: isize = 3;
const WS_POPUP: u32 = 0x8000_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_DISABLED: u32 = 0x0800_0000;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
const WS_EX_NOREDIRECTIONBITMAP: isize = 0x0020_0000;
const GWLP_USERDATA: i32 = -21;
const GW_HWNDPREV: u32 = 3;
const HWND_BOTTOM: isize = 1;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_SHOWWINDOW: u32 = 0x0040;
const IDC_ARROW: usize = 32512;
const ERROR_CLASS_ALREADY_EXISTS: i32 = 1410;

// Windows' own structs, field for field as its headers lay them out.

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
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

/// WNDCLASSEXW.
#[repr(C)]
#[allow(dead_code)]
struct WindowClass {
    size: u32,
    style: u32,
    procedure: unsafe extern "system" fn(Handle, u32, usize, isize) -> isize,
    class_extra: i32,
    window_extra: i32,
    instance: Handle,
    icon: Handle,
    cursor: Handle,
    background: Handle,
    menu_name: *const u16,
    class_name: *const u16,
    small_icon: Handle,
}

/// MSG.
#[repr(C)]
#[allow(dead_code)]
struct Message {
    hwnd: Handle,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    point: Point,
}

/// PAINTSTRUCT.
#[repr(C)]
#[allow(dead_code)]
struct PaintStruct {
    dc: Handle,
    erase: i32,
    paint: Rect,
    restore: i32,
    inc_update: i32,
    reserved: [u8; 32],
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
    fn GetWindowThreadProcessId(hwnd: Handle, pid: *mut u32) -> u32;
    fn RegisterClassExW(class: *const WindowClass) -> u16;
    fn CreateWindowExW(ex_style: u32, class: *const u16, title: *const u16, style: u32, x: i32, y: i32, w: i32,
                       h: i32, parent: Handle, menu: Handle, instance: Handle, param: *mut c_void) -> Handle;
    fn DestroyWindow(hwnd: Handle) -> i32;
    fn DefWindowProcW(hwnd: Handle, message: u32, wparam: usize, lparam: isize) -> isize;
    fn GetMessageW(message: *mut Message, hwnd: Handle, first: u32, last: u32) -> i32;
    fn DispatchMessageW(message: *const Message) -> isize;
    fn PostThreadMessageW(thread: u32, message: u32, wparam: usize, lparam: isize) -> i32;
    fn PostMessageW(hwnd: Handle, message: u32, wparam: usize, lparam: isize) -> i32;
    fn ShowWindowAsync(hwnd: Handle, show: i32) -> i32;
    fn BeginPaint(hwnd: Handle, paint: *mut PaintStruct) -> Handle;
    fn EndPaint(hwnd: Handle, paint: *const PaintStruct) -> i32;
    fn SetWindowPos(hwnd: Handle, after: Handle, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    fn SetWindowLongPtrW(hwnd: Handle, index: i32, value: isize) -> isize;
    fn GetShellWindow() -> Handle;
    fn IsWindow(hwnd: Handle) -> i32;
    fn MapWindowPoints(from: Handle, to: Handle, points: *mut Point, count: u32) -> i32;
    fn SetLayeredWindowAttributes(hwnd: Handle, key: u32, alpha: u8, flags: u32) -> i32;
    fn SetTimer(hwnd: Handle, id: usize, ms: u32, call: *const c_void) -> usize;
    fn EnumDisplayMonitors(dc: Handle, clip: *const Rect,
                           each: unsafe extern "system" fn(Handle, Handle, *mut Rect, isize) -> i32, data: isize) -> i32;
    fn LoadCursorW(instance: Handle, name: *const u16) -> Handle;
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
    fn CreatePipe(read: *mut Handle, write: *mut Handle, security: *mut c_void, size: u32) -> i32;
    fn SetHandleInformation(handle: Handle, mask: u32, flags: u32) -> i32;
    fn WaitForSingleObject(handle: Handle, ms: u32) -> u32;
    fn TerminateProcess(process: Handle, code: u32) -> i32;
    fn IsProcessInJob(process: Handle, job: Handle, result: *mut i32) -> i32;
    fn GetPackageFullName(process: Handle, length: *mut u32, name: *mut u16) -> i32;
    fn GetModuleHandleW(name: *const u16) -> Handle;
    fn GetThreadId(thread: Handle) -> u32;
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

/// Put a program on the second desktop in `job`, so it ends with the Agent screen.
/// A Store app cannot join the job: Windows has put it in a job of its own. A
/// new job made just for it sits inside that one and ends the app the same
/// way, and only that app. Without one, Paint and ChatGPT stayed running on
/// the second desktop after the Agent screen had gone (seen).
unsafe fn put_in_job(job: Handle, process: Handle, what: &str) {
    if AssignProcessToJobObject(job, process) == 0 {
        let own = kill_on_close_job().unwrap_or(null_mut());
        if !own.is_null() && AssignProcessToJobObject(own, process) != 0 {
            EXTRA_JOBS.lock().unwrap().push(own as usize);
        } else {
            eprintln!("{what} could not be put in a job: it will not end with the Agent screen");
            if !own.is_null() {
                CloseHandle(own);
            }
        }
    }
}

/// Start `command` with its windows on `desktop`, and put it in `job` right
/// after (put_in_job), so it ends with the Agent screen. It is started as any
/// program starts another: not paused first (a program started paused, put in
/// a job and then let go is what an antivirus took for a threat, see the top
/// of this file).
///
/// The job is not named in the start-up attributes, though that would put the
/// program in it from its first moment. Tried and measured with Paint: Windows
/// then made its own job for the Store app INSIDE the Agent screen's, the user's
/// own Paint, opened later on their desktop, joined that job, and stopping the
/// Agent screen closed it too. Started plainly, the order is the other way round:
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
    put_in_job(job, pi.process, command);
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
/// Windows' own language box ("ENG"). On a desktop that is not the user's,
/// Explorer shows it as two small windows of its own at the bottom right, above
/// every app; in the picture they are a black square.
const LANGUAGE_BOX: [&str; 2] = ["UAC Input Indicator", "UAC_InputIndicatorOverlayWnd"];
/// File Explorer's folder windows, whichever program holds them.
const FOLDER_WINDOW: &str = "CabinetWClass";
/// How long the folder windows are given to close, and their entries to go after them.
const FOLDERS_CLOSE: Duration = Duration::from_secs(3);
const FOLDERS_LEAVE: Duration = Duration::from_millis(300);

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

/// The top-level windows of one class on this thread's desktop.
unsafe fn windows_of(class: &str) -> Vec<usize> {
    let class = wide(class);
    let mut found = Vec::new();
    let mut hwnd = FindWindowExW(null_mut(), null_mut(), class.as_ptr(), null());
    while !hwnd.is_null() && found.len() < 1000 {
        found.push(hwnd as usize);
        hwnd = FindWindowExW(null_mut(), hwnd, class.as_ptr(), null());
    }
    found
}

/// Take the language box off the second desktop. Hidden once it stays hidden,
/// with apps and folders opened and closed after it (measured); it is looked
/// at with the Store apps all the same, as a new Explorer makes it anew.
unsafe fn hide_language_box() {
    for class in LANGUAGE_BOX {
        for hwnd in windows_of(class) {
            if IsWindowVisible(hwnd as Handle) != 0 {
                ShowWindowAsync(hwnd as Handle, SW_HIDE);
            }
        }
    }
}

/// Close every folder window on a second desktop as its Close button does, and
/// wait till they have gone. Windows keeps ONE list of the user's folder
/// windows, for both desktops. A folder window open here is in it as "opening"
/// for as long as it lives, and while it is, the same folder does not open on
/// the user's own desktop: Explorer there waits for the window that is coming
/// (measured: no window came for This PC, for hours). The entry goes when the
/// window closes (0.1 s after, measured). It stays for good when the window's
/// program is ended instead, till the user's Explorer starts again. So the
/// folder windows are closed before anything here is ended. A folder opened by
/// a program (explorer.exe with a folder, as the shell tool starts one) is held
/// by a File Explorer that Windows starts itself, outside the Agent screen's
/// job: that one leaves by itself once its window has closed. `left_over`: at
/// a start, for what a run that was ended by force left here; nothing is
/// closed then while Explorer's desktop is here, which is another program of
/// the app with its Agent screen up.
unsafe fn close_folders(desk: usize, left_over: bool) {
    let closing = thread::spawn(move || unsafe {
        if SetThreadDesktop(desk as Handle) == 0 || (left_over && !GetShellWindow().is_null()) {
            return;
        }
        let open = windows_of(FOLDER_WINDOW);
        for &hwnd in &open {
            PostMessageW(hwnd as Handle, WM_CLOSE, 0, 0);
        }
        // Explorer keeps a hidden one ready for the next open, which may stay: only those on show are waited for.
        let shown: Vec<usize> = open.into_iter().filter(|&hwnd| IsWindowVisible(hwnd as Handle) != 0).collect();
        if shown.is_empty() {
            return;
        }
        let deadline = Instant::now() + FOLDERS_CLOSE;
        while Instant::now() < deadline && shown.iter().any(|&hwnd| IsWindowVisible(hwnd as Handle) != 0) {
            thread::sleep(Duration::from_millis(20));
        }
        thread::sleep(FOLDERS_LEAVE);
    });
    let _ = closing.join();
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
/// A window that does not reach into the picture's part of the screen (one on
/// another monitor) leaves nothing in it, and is not asked.
unsafe fn paint_window(canvas: Handle, screen: Handle, hwnd: Handle, frames: &Frames) {
    let mut r = Rect::default();
    if GetWindowRect(hwnd, &mut r) == 0 {
        return;
    }
    if r.right <= frames.x0 || r.bottom <= frames.y0 || r.left >= frames.x0 + frames.width
        || r.top >= frames.y0 + frames.height
    {
        return;
    }
    if !answers(hwnd) {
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

/// One picture of this thread's desktop, the part `frames` names: the Agent
/// screen's own wallpaper when it covers that part (wallpaper_first), else your
/// wallpaper; then every window on show above that, from the bottom up. With
/// the Agent screen's wallpaper behind the desktop's icons, neither is painted
/// first: Explorer's desktop window, the lowest of those windows, brings the
/// wallpaper and the icons on it (IN_DESKTOP). Gives back its pixels, top row
/// first, four bytes each (blue, green, red, unused).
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
    let windows = visible_windows();
    let above = wallpaper_first(frames, &windows, bits as *mut u8);
    if above == windows.len() && !windows.contains(&IN_DESKTOP.load(Ordering::SeqCst)) {
        PaintDesktop(canvas);
    }
    for &hwnd in windows[..above].iter().rev() {
        paint_window(canvas, screen, hwnd as Handle, frames);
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

/// An app's own window: titled and at least 100 by 100, and not the
/// desktop or a taskbar. While the second
/// desktop is new, Explorer's own windows come up there too, the desktop
/// ("Program Manager") and small untitled ones (seen): those are not.
unsafe fn is_app_window(hwnd: Handle) -> bool {
    let f = frame_of(hwnd);
    let shell = ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"];
    !title_of(hwnd).trim().is_empty() && f.right - f.left >= 100 && f.bottom - f.top >= 100
        && !shell.contains(&class_of(hwnd).as_str())
}

// ---------------------------------------------------------------- the device: the app's agent works here

/// A Store app the shell starts here is started by Windows outside the
/// Agent screen's job, though as the shell's own child and on this desktop
/// (measured with Paint: it stayed after the Agent screen had gone). So each Store
/// app with a window on the second desktop that is in no job of the Agent screen
/// is put in one (put_in_job): device_loop looks at least once a second and
/// before each request. Only Store apps are looked at. `looked`: the
/// processes with a window here at the last look; each new one is looked at
/// once. The app's own process is passed over: push_screen's button is a
/// window of it here, and from inside this job the guard that brings the
/// user's screen back would be ended with the app.
unsafe fn keep_in_jobs(job: Handle, looked: &mut HashSet<u32>) {
    let mut now = HashSet::new();
    let mut hwnd = GetTopWindow(null_mut());
    for _ in 0..5000 {
        if hwnd.is_null() {
            break;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != 0 && pid != std::process::id() && now.insert(pid) && !looked.contains(&pid) {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
            if !process.is_null() {
                let (mut length, mut inside) = (0u32, 0i32);
                if GetPackageFullName(process, &mut length, null_mut()) == ERROR_INSUFFICIENT_BUFFER
                    && IsProcessInJob(process, job, &mut inside) != 0
                    && inside == 0
                {
                    put_in_job(job, process, "a Store app");
                }
                CloseHandle(process);
            }
        }
        hwnd = GetWindow(hwnd, GW_HWNDNEXT);
    }
    *looked = now;
}

/// Start a program on the second desktop for the agent, its window
/// maximized, and wait up to 10 seconds for a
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
    /// The wallpaper's thread, once a wallpaper was asked for (show_wallpaper).
    wallpaper: Option<thread::JoinHandle<()>>,
}

/// The app's one second desktop: none until start(), none again after stop().
static DEVICE: Mutex<Option<Device>> = Mutex::new(None);

/// How long one request may take before Python is told it did not answer. A
/// program is given 10 seconds to show a window: this is well beyond that.
const ASK_TIMEOUT: Duration = Duration::from_secs(120);

const STOPPED: &str = "the Agent screen has stopped";

/// The second desktop's own thread. It reads the picture's place while it is
/// still on your desktop (the screen without the taskbar strip, in real
/// pixels: the setting is this thread's alone, the app's other threads keep
/// theirs), joins the second desktop before it owns any window, and then
/// answers one request at a time until the line to it closes, keeps the
/// Store apps here in a job of the Agent screen (keep_in_jobs) and the language
/// box off it (hide_language_box). `ready` is told once, when it can answer,
/// or why it cannot.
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
    if ready.send(Ok([frames.x0, frames.y0, frames.width, frames.height])).is_err() {
        return;
    }
    let mut looked = HashSet::new();
    loop {
        keep_in_jobs(job as Handle, &mut looked);
        hide_language_box();
        let (ask, tell) = match asked.recv_timeout(Duration::from_secs(1)) {
            Ok(next) => next,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        if stopping.load(Ordering::SeqCst) {
            let _ = tell.send(Err(STOPPED.to_string()));
            continue;
        }
        let reply = match ask {
            Ask::Shot => capture(&frames).map(Answer::Picture),
            Ask::Launch(command) => device_open(command.trim(), job as Handle).map(Answer::Json),
        };
        let _ = tell.send(reply); // nobody waits any more: the next one may
    }
}

/// End every app on a second desktop and let it go. Its thread ends with the
/// request it is on; the job and the desktop are closed once it has left. If
/// it has not after two seconds (a program it started is still coming up),
/// the apps are ended all the same and the two handles stay open for that
/// thread: Windows closes them with the app. The wallpaper goes after the
/// apps: its thread has to leave the desktop too before that can be closed.
/// Before the apps are ended, the folder windows are closed (close_folders).
unsafe fn close_device(device: Device) {
    device.stopping.store(true, Ordering::SeqCst);
    drop(device.asks);
    let deadline = Instant::now() + Duration::from_secs(2);
    while !device.worker.is_finished() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(20));
    }
    close_folders(device.desk, false);
    for extra in EXTRA_JOBS.lock().unwrap().drain(..) {
        TerminateJobObject(extra as Handle, 0);
        CloseHandle(extra as Handle);
    }
    TerminateJobObject(device.job as Handle, 0);
    let unpainted = match device.wallpaper {
        Some(painter) => end_wallpaper(painter),
        None => true,
    };
    if device.worker.is_finished() {
        let _ = device.worker.join();
        CloseHandle(device.job as Handle);
        if unpainted {
            CloseDesktop(device.desk as Handle);
        }
    }
}

/// The second desktop, made on first use: the desktop, the job that ends its
/// apps, its thread, and Explorer on it (the wallpaper and the desktop's own
/// windows). Folder windows a run that was ended by force left on it are
/// closed first (close_folders). Gives back the picture's place on the screen.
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
    let up = Device { asks, stopping, screen: [0; 4], desk: on_desk, job: in_job, worker, wallpaper: None };
    let screen = match screen {
        Ok(screen) => screen,
        Err(e) => {
            close_device(up);
            return Err(e);
        }
    };
    close_folders(on_desk, true); // of a run that was ended by force: they block those folders on the user's desktop
    let windir = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
    if let Err(e) = start_on_desktop(&format!("{windir}\\explorer.exe"), DESKTOP, job, None) {
        eprintln!("Explorer did not start on the second desktop: {e}");
    }
    *device = Some(Device { screen, ..up });
    Ok(screen)
}

// ---------------------------------------------------------------- the wallpaper

/// The second desktop's own wallpaper: a picture of the app's, so that nobody
/// takes the Agent screen for their own desktop. Windows keeps one wallpaper
/// for a user, the same on every desktop of theirs, so that setting is left
/// alone. The picture is shown by windows of the app's own instead, one over
/// each monitor, behind the desktop's icons where Explorer's desktop has room
/// for a window there (behind_icons): the icons show on it, and open what
/// they stand for, as on your own desktop. Where it has none, and until
/// Explorer's desktop is up, each is a window directly above Explorer's
/// desktop, which then stays unseen under it with its icons, and below every
/// app. Such a window has no title, is never the active one and does nothing
/// with a click, so no tool takes it for an app's window. It holds the
/// picture already cut to its monitor's shape from the middle and scaled to
/// its size, so a paint is one copy.
const WALLPAPER_CLASS: &str = "AutoCuaAgentWallpaper";

/// One wallpaper window, the picture it copies from (and where that picture's
/// pixels lie), and its monitor's place.
struct Sheet {
    hwnd: Handle,
    dc: Handle,
    bitmap: Handle,
    bits: *mut c_void,
    old: Handle,
    place: Rect,
}

/// The wallpaper windows for the Agent screen's pictures: each window, its
/// monitor's place, and where its pixels lie (rows from the top, four bytes a
/// pixel). The wallpaper's thread takes a window out of this list before it
/// frees its pixels, and a picture copies them under the same lock. Only the
/// windows that lie above Explorer's desktop are in it: behind the icons the
/// desktop's picture is Explorer's to paint (IN_DESKTOP).
static PAINTED: Mutex<Vec<(usize, Rect, usize)>> = Mutex::new(Vec::new());

/// Explorer's desktop window while the wallpaper's windows are inside it,
/// behind its icons; 0 while they are not. Its own picture is then the whole
/// desktop: the Agent screen's wallpaper with the icons on it (capture).
static IN_DESKTOP: AtomicUsize = AtomicUsize::new(0);

/// Where a wallpaper window shows behind the desktop's icons, on this thread's
/// desktop: Explorer's desktop window and, inside it, the window of its icons.
/// There is room when the icons are a layer of their own in a desktop window
/// that has no picture of its own, with Explorer's own wallpaper in one more
/// window under them: a window put directly under the icons' one shows
/// between the two (tried on Windows 11 build 26300; before Explorer's own
/// wallpaper window was there, one put there did not show). None where
/// Explorer's desktop is not made so (one window that draws your wallpaper
/// and the icons, with no room between), and while it is not up.
unsafe fn behind_icons() -> Option<(Handle, Handle)> {
    let desktop = GetShellWindow();
    if desktop.is_null() || IsWindowVisible(desktop) == 0
        || GetWindowLongPtrW(desktop, GWL_EXSTYLE) & WS_EX_NOREDIRECTIONBITMAP == 0
    {
        return None;
    }
    let icons = FindWindowExW(desktop, null_mut(), wide("SHELLDLL_DefView").as_ptr(), null());
    if icons.is_null() || GetWindowLongPtrW(icons, GWL_EXSTYLE) & WS_EX_LAYERED == 0
        || FindWindowExW(desktop, null_mut(), wide("WorkerW").as_ptr(), null()).is_null()
    {
        return None;
    }
    Some((desktop, icons))
}

/// Begin a picture with the Agent screen's own wallpaper, when a wallpaper
/// window that is in its place covers the picture's part of the screen: its
/// pixels are copied straight in, and the count of the windows above it is
/// given back, the only ones left to paint. What lies under it is Explorer's
/// desktop, which took 75 to 120 ms of every picture to paint (PaintDesktop
/// and its own window, measured) and shows nowhere; asking the wallpaper
/// window itself for its picture took 22 ms more. With no such window
/// nothing is copied, and every window is to paint.
unsafe fn wallpaper_first(frames: &Frames, windows: &[usize], pixels: *mut u8) -> usize {
    let painted = PAINTED.lock().unwrap_or_else(|broken| broken.into_inner());
    for (above, &hwnd) in windows.iter().enumerate() {
        let Some(&(_, place, from)) = painted.iter().find(|sheet| sheet.0 == hwnd) else {
            continue;
        };
        let mut now = Rect::default();
        if GetWindowRect(hwnd as Handle, &mut now) == 0 || now != place {
            continue; // something moved it: it is painted where it is, as any window
        }
        if place.left <= frames.x0 && place.top <= frames.y0 && place.right >= frames.x0 + frames.width
            && place.bottom >= frames.y0 + frames.height
        {
            let wide = (place.right - place.left) as usize;
            let (skip_x, skip_y) = ((frames.x0 - place.left) as usize, (frames.y0 - place.top) as usize);
            let row = frames.width as usize * 4;
            for y in 0..frames.height as usize {
                let line = (from as *const u8).add(((skip_y + y) * wide + skip_x) * 4);
                std::ptr::copy_nonoverlapping(line, pixels.add(y * row), row);
            }
            return above;
        }
    }
    windows.len()
}

/// A wallpaper window's answers: its picture for a paint and for PrintWindow,
/// "do not make me active" for a click, and nothing when asked to close.
unsafe extern "system" fn wallpaper_proc(hwnd: Handle, message: u32, wparam: usize, lparam: isize) -> isize {
    let picture = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as Handle;
    match message {
        WM_PAINT => {
            let mut paint: PaintStruct = zeroed();
            let dc = BeginPaint(hwnd, &mut paint);
            let r = paint.paint;
            BitBlt(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, picture, r.left, r.top, SRCCOPY);
            EndPaint(hwnd, &paint);
            0
        }
        WM_PRINTCLIENT => {
            let mut r = Rect::default();
            GetWindowRect(hwnd, &mut r);
            BitBlt(wparam as Handle, 0, 0, r.right - r.left, r.bottom - r.top, picture, 0, 0, SRCCOPY);
            0
        }
        WM_ERASEBKGND => 1,
        WM_MOUSEACTIVATE => MA_NOACTIVATE,
        WM_CLOSE => 0,
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

unsafe extern "system" fn add_monitor(_monitor: Handle, _dc: Handle, place: *mut Rect, found: isize) -> i32 {
    (*(found as *mut Vec<Rect>)).push(*place);
    1
}

/// Every monitor's place on the screen, in real pixels.
unsafe fn monitors() -> Vec<Rect> {
    let mut found: Vec<Rect> = Vec::new();
    EnumDisplayMonitors(null_mut(), null(), add_monitor, &mut found as *mut Vec<Rect> as isize);
    found
}

/// A wallpaper window over one monitor, not shown yet: the picture cut to the
/// monitor's shape from the middle and scaled to its size. With `home`
/// (Explorer's desktop window, behind_icons) it is made inside that window, a
/// layer of its own there that takes no click; with none, a window of the
/// desktop itself.
unsafe fn sheet(picture: &DynamicImage, place: Rect, class: &[u16], instance: Handle, home: Handle) -> Option<Sheet> {
    let (w, h) = (place.right - place.left, place.bottom - place.top);
    if !(0 < w && w <= 16384 && 0 < h && h <= 16384) {
        return None;
    }
    let fitted = picture.resize_to_fill(w as u32, h as u32, FilterType::Lanczos3).into_rgb8();
    let screen = GetDC(null_mut());
    let dc = CreateCompatibleDC(screen);
    let mut bits: *mut c_void = null_mut();
    let bitmap = CreateDIBSection(screen, &bitmap_info(w, h), DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    ReleaseDC(null_mut(), screen);
    let hwnd = if dc.is_null() || bitmap.is_null() || bits.is_null() {
        null_mut()
    } else if home.is_null() {
        CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, class.as_ptr(), null(), WS_POPUP, place.left, place.top,
                        w, h, null_mut(), null_mut(), instance, null_mut())
    } else {
        let mut at = place; // a place inside `home` is counted from that window's corner
        MapWindowPoints(null_mut(), home, &mut at as *mut Rect as *mut Point, 2);
        let inside = CreateWindowExW(WS_EX_LAYERED as u32 | WS_EX_NOACTIVATE, class.as_ptr(), null(),
                                     WS_CHILD | WS_DISABLED, at.left, at.top, w, h, home, null_mut(), instance, null_mut());
        // A layer shows nothing until it is told how strong it is: whole.
        if !inside.is_null() && SetLayeredWindowAttributes(inside, 0, 255, LWA_ALPHA) == 0 {
            DestroyWindow(inside);
            null_mut()
        } else {
            inside
        }
    };
    if hwnd.is_null() {
        DeleteObject(bitmap);
        DeleteDC(dc);
        return None;
    }
    // Its rows, top first: blue, green, red and one unused byte for each pixel.
    let rows = std::slice::from_raw_parts_mut(bits as *mut u8, w as usize * h as usize * 4);
    for (row, from) in rows.chunks_exact_mut(w as usize * 4).zip(fitted.rows()) {
        for (to, pixel) in row.chunks_exact_mut(4).zip(from) {
            to.copy_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
        }
    }
    let old = SelectObject(dc, bitmap);
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, dc as isize);
    Some(Sheet { hwnd, dc, bitmap, bits, old, place })
}

/// Puts the wallpaper windows where a wallpaper is, when something has moved
/// them or Explorer's desktop came up after them: directly above the highest
/// of Explorer's desktop windows on show (one that covers a whole monitor),
/// and at the very bottom while it has none.
unsafe fn keep_under(sheets: &[Sheet]) {
    let mut floor = null_mut();
    let mut hwnd = GetTopWindow(null_mut());
    for _ in 0..5000 {
        if hwnd.is_null() {
            break;
        }
        if IsWindowVisible(hwnd) != 0 && ["Progman", "WorkerW"].contains(&class_of(hwnd).as_str()) {
            let mut r = Rect::default();
            GetWindowRect(hwnd, &mut r);
            let covers = |m: &Rect| r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom;
            if sheets.iter().any(|sheet| covers(&sheet.place)) {
                floor = hwnd;
                break;
            }
        }
        hwnd = GetWindow(hwnd, GW_HWNDNEXT);
    }
    let in_place = sheets.iter().all(|sheet| {
        let mut below = GetWindow(sheet.hwnd, GW_HWNDNEXT); // the next window on show under it
        for _ in 0..5000 {
            if below.is_null() || IsWindowVisible(below) != 0 {
                break;
            }
            below = GetWindow(below, GW_HWNDNEXT);
        }
        below == floor || sheets.iter().any(|other| other.hwnd == below)
    });
    if in_place {
        return;
    }
    for sheet in sheets {
        // Under the window that lies on Explorer's desktop now: so directly above that desktop.
        let above = if floor.is_null() { HWND_BOTTOM as Handle } else { GetWindow(floor, GW_HWNDPREV) };
        if above != sheet.hwnd {
            SetWindowPos(sheet.hwnd, above, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE);
        }
    }
}

/// The same for wallpaper windows inside Explorer's desktop window (`home`):
/// directly under the window of its icons, each at its monitor's place, when
/// Explorer has put a window of its own between (its wallpaper's, seen while
/// it starts) or has moved its desktop window (a monitor came or went: a
/// place inside it is counted from its corner).
unsafe fn keep_behind(sheets: &[Sheet], home: Handle, icons: Handle) {
    let mine = |hwnd: Handle| sheets.iter().any(|sheet| sheet.hwnd == hwnd);
    let mut below = icons;
    let mut in_place = true;
    for _ in sheets {
        below = GetWindow(below, GW_HWNDNEXT); // the next one under it that is on show, or one of these
        for _ in 0..5000 {
            if below.is_null() || mine(below) || IsWindowVisible(below) != 0 {
                break;
            }
            below = GetWindow(below, GW_HWNDNEXT);
        }
        let mut now = Rect::default();
        if !mine(below) || GetWindowRect(below, &mut now) == 0
            || !sheets.iter().any(|sheet| sheet.hwnd == below && sheet.place == now)
        {
            in_place = false;
            break;
        }
    }
    if in_place {
        return;
    }
    for sheet in sheets {
        let mut at = sheet.place;
        MapWindowPoints(null_mut(), home, &mut at as *mut Rect as *mut Point, 2);
        SetWindowPos(sheet.hwnd, icons, at.left, at.top, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

/// A wallpaper window over each monitor, put in its place among the windows,
/// then shown. The picture (a JPEG file) is read for this and let go after:
/// only each window's own cut of it is kept. `home`: Explorer's desktop
/// window and its icons' window, when the windows go behind the icons
/// (behind_icons). Gives back the windows and where they are: `home`, or
/// none when Explorer's desktop window took no window inside it and they
/// were made above it instead.
unsafe fn lay_out(file: &str, places: &[Rect], class: &[u16], instance: Handle, home: Option<(Handle, Handle)>)
                  -> Res<(Vec<Sheet>, Option<(Handle, Handle)>)> {
    if places.is_empty() {
        return Err("no monitor to show the wallpaper on".to_string()); // asked again a second later
    }
    let picture = std::fs::read(file)
        .map_err(|e| e.to_string())
        .and_then(|bytes| image::load_from_memory_with_format(&bytes, ImageFormat::Jpeg).map_err(|e| e.to_string()))
        .map_err(|e| format!("could not read the wallpaper {file}: {e}"))?;
    let made = |inside: Handle| -> Vec<Sheet> {
        places.iter().filter_map(|&place| sheet(&picture, place, class, instance, inside)).collect()
    };
    let mut home = home;
    let mut sheets = home.map_or_else(Vec::new, |(desktop, _)| made(desktop));
    if sheets.is_empty() {
        home = None;
        sheets = made(null_mut());
    }
    if sheets.is_empty() {
        return Err(format!("could not make a window for the wallpaper on any of {} monitors", places.len()));
    }
    match home {
        Some((desktop, icons)) => keep_behind(&sheets, desktop, icons),
        None => keep_under(&sheets),
    }
    for sheet in &sheets {
        SetWindowPos(sheet.hwnd, null_mut(), 0, 0, 0, 0,
                     SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
    if home.is_none() {
        let mut painted = PAINTED.lock().unwrap_or_else(|broken| broken.into_inner());
        painted.extend(sheets.iter().map(|sheet| (sheet.hwnd as usize, sheet.place, sheet.bits as usize)));
    }
    Ok((sheets, home))
}

/// The windows go, and their pictures: out of the pictures' list first, so
/// that no picture copies pixels that are freed.
unsafe fn take_down(sheets: Vec<Sheet>) {
    PAINTED
        .lock()
        .unwrap_or_else(|broken| broken.into_inner())
        .retain(|painted| !sheets.iter().any(|sheet| sheet.hwnd as usize == painted.0));
    for sheet in sheets {
        DestroyWindow(sheet.hwnd);
        SelectObject(sheet.dc, sheet.old);
        DeleteObject(sheet.bitmap);
        DeleteDC(sheet.dc);
    }
}

/// The wallpaper's own thread. It joins the second desktop before it owns any
/// window, lays a window over each monitor, and then answers what they are
/// asked (a paint, a picture, the scan's questions) until it is told to quit.
/// Once a second it lays them out again if the monitors changed, if
/// Explorer's desktop came up with room behind its icons or went, or if a
/// window of its own is gone (the new windows first, then the old ones go,
/// so the wallpaper is never away), and puts them back in their place among
/// the windows. Not while the Agent screen is going (`stopping`): its
/// Explorer ends first then, and nothing is laid out for the moment that is
/// left. `ready` is told once: the windows are up, or why not.
unsafe fn wallpaper_loop(desk: usize, file: String, ready: Sender<Res<()>>, stopping: Arc<AtomicBool>) {
    SetThreadDpiAwarenessContext(DPI_PER_MONITOR_AWARE_V2);
    if SetThreadDesktop(desk as Handle) == 0 {
        let _ = ready.send(Err(last_error("the wallpaper could not join the second desktop")));
        return;
    }
    let name = wide(WALLPAPER_CLASS);
    let instance = GetModuleHandleW(null());
    let class = WindowClass {
        size: size_of::<WindowClass>() as u32,
        style: 0,
        procedure: wallpaper_proc,
        class_extra: 0,
        window_extra: 0,
        instance,
        icon: null_mut(),
        cursor: LoadCursorW(null_mut(), IDC_ARROW as *const u16),
        background: null_mut(),
        menu_name: null(),
        class_name: name.as_ptr(),
        small_icon: null_mut(),
    };
    // The class stays for as long as the app runs: a later Agent screen finds it there.
    if RegisterClassExW(&class) == 0
        && std::io::Error::last_os_error().raw_os_error() != Some(ERROR_CLASS_ALREADY_EXISTS)
    {
        let _ = ready.send(Err(last_error("could not make the wallpaper's kind of window")));
        return;
    }
    let desktop_of = |home: Option<(Handle, Handle)>| home.map_or(null_mut(), |(desktop, _)| desktop);
    let mut places = monitors();
    let wanted = behind_icons();
    let (mut sheets, mut home) = match lay_out(&file, &places, &name, instance, wanted) {
        Ok(up) => up,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    // A desktop window of Explorer's that took no wallpaper window inside it: not asked again.
    let mut refused = if home.is_none() { desktop_of(wanted) } else { null_mut() };
    IN_DESKTOP.store(desktop_of(home) as usize, Ordering::SeqCst);
    let _ = ready.send(Ok(()));
    SetTimer(null_mut(), 0, 1000, null());
    let mut message: Message = zeroed();
    while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
        if message.hwnd.is_null() && message.message == WM_TIMER {
            if stopping.load(Ordering::SeqCst) {
                continue;
            }
            let now = monitors();
            let wanted = behind_icons().filter(|&(desktop, _)| desktop != refused);
            let gone = sheets.iter().any(|sheet| IsWindow(sheet.hwnd) == 0);
            if now != places || desktop_of(wanted) != desktop_of(home) || gone {
                if let Ok((new, new_home)) = lay_out(&file, &now, &name, instance, wanted) {
                    take_down(std::mem::replace(&mut sheets, new));
                    places = now;
                    home = new_home;
                    if home.is_none() && wanted.is_some() {
                        refused = desktop_of(wanted);
                    }
                    IN_DESKTOP.store(desktop_of(home) as usize, Ordering::SeqCst);
                }
            }
            match wanted.filter(|&(desktop, _)| desktop == desktop_of(home)) {
                Some((desktop, icons)) => keep_behind(&sheets, desktop, icons), // its icons' window, as it is now
                None if home.is_none() => keep_under(&sheets),
                None => {} // inside a desktop window that is no more, and no new windows yet: tried again in a second
            }
        } else {
            DispatchMessageW(&message);
        }
    }
    IN_DESKTOP.store(0, Ordering::SeqCst);
    take_down(sheets);
}

/// Tell a wallpaper's thread to quit, and wait for it up to two seconds: its
/// windows go with it. Whether it has left the desktop.
unsafe fn end_wallpaper(painter: thread::JoinHandle<()>) -> bool {
    let thread_id = GetThreadId(painter.as_raw_handle() as Handle);
    let deadline = Instant::now() + Duration::from_secs(2);
    while !painter.is_finished() && Instant::now() < deadline {
        PostThreadMessageW(thread_id, WM_QUIT, 0, 0); // again each time: it takes none before it has a window
        thread::sleep(Duration::from_millis(20));
    }
    let left = painter.is_finished();
    if left {
        let _ = painter.join();
    }
    left
}

/// Show a picture (a JPEG file) as the wallpaper of the second desktop that is
/// up. One that already shows there stays: the call changes nothing then.
unsafe fn show_wallpaper(file: &str) -> Res<()> {
    let mut device = DEVICE.lock().map_err(|_| STOPPED.to_string())?;
    let Some(up) = device.as_mut().filter(|up| !up.worker.is_finished()) else {
        return Err("the Agent screen is not started".to_string());
    };
    if up.wallpaper.as_ref().is_some_and(|painter| !painter.is_finished()) {
        return Ok(());
    }
    let (ready, is_ready) = channel();
    let (desk, file, stopping) = (up.desk, file.to_string(), up.stopping.clone());
    // Kept from here on, whatever it answers: close_device ends it before the desktop is closed.
    up.wallpaper = Some(thread::spawn(move || unsafe { wallpaper_loop(desk, file, ready, stopping) }));
    match is_ready.recv_timeout(Duration::from_secs(30)) {
        Ok(came_up) => came_up,
        Err(_) => Err("the wallpaper did not come up".to_string()),
    }
}

// ---------------------------------------------------------------- the shell tool's command, run here

/// How long a shell command may run on the second desktop, as on your desktop
/// (coder/sandbox/service.rs): ten minutes in all, and one minute with no
/// output, after which it is taken to wait for input and is ended.
const RUN_TIMEOUT: Duration = Duration::from_secs(600);
const RUN_IDLE: Duration = Duration::from_secs(60);

/// How a command run on the second desktop ended.
#[derive(Clone, Copy)]
enum Ended {
    Exited(u32),
    TimedOut,
    Idle,
}

/// One argument added to a command line, quoted as the program reads it back:
/// what Rust's Command does for the shell on your desktop.
fn push_arg(line: &mut String, arg: &str) {
    line.push(' ');
    let quote = arg.is_empty() || arg.contains([' ', '\t']);
    if quote {
        line.push('"');
    }
    let mut backslashes = 0;
    for c in arg.chars() {
        if c == '\\' {
            backslashes += 1;
        } else {
            if c == '"' {
                // the backslashes before a quote doubled, and one more for the quote
                line.extend(std::iter::repeat('\\').take(backslashes + 1));
            }
            backslashes = 0;
        }
        line.push(c);
    }
    if quote {
        line.extend(std::iter::repeat('\\').take(backslashes));
        line.push('"');
    }
}

/// A pipe for the command's output: this end, read here, and its end, which
/// the command inherits.
unsafe fn output_pipe() -> Res<(File, File)> {
    let (mut ours, mut theirs): (Handle, Handle) = (null_mut(), null_mut());
    if CreatePipe(&mut ours, &mut theirs, null_mut(), 0) == 0 {
        return Err(last_error("could not make a pipe for the command's output"));
    }
    SetHandleInformation(theirs, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
    Ok((File::from_raw_handle(ours), File::from_raw_handle(theirs)))
}

/// What one pipe gives, read on a thread of its own as it comes.
fn read_all(mut pipe: File) -> (Arc<Mutex<Vec<u8>>>, thread::JoinHandle<()>) {
    let got = Arc::new(Mutex::new(Vec::new()));
    let fill = got.clone();
    let reader = thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        while let Ok(n) = pipe.read(&mut chunk) {
            if n == 0 {
                break;
            }
            fill.lock().unwrap().extend_from_slice(&chunk[..n]);
        }
    });
    (got, reader)
}

/// Run one PowerShell command on the second desktop, in `folder`, as the shell
/// tool runs one on your desktop (coder/sandbox/service.rs): `powershell
/// -NoProfile -Command`, no console window, its output read through pipes.
/// A new program takes the desktop of the one that starts it, so what the
/// command starts opens here, never on your screen. The shell is put in the
/// Agent screen's job right after it starts, not paused, as start_on_desktop puts
/// a program, so what it starts ends with the Agent screen. Its environment is the
/// one Explorer gives (fresh_environment). Its input is NUL: a command that
/// reads some gets none and goes on. Gives back its output, how it ended and
/// the shell's process id: what the command starts are its children.
unsafe fn run_on_desktop(command: &str, folder: &str) -> Res<(Vec<u8>, Vec<u8>, Ended, u32)> {
    if command.contains('\0') || folder.contains('\0') {
        return Err("embedded null byte".to_string());
    }
    let windir = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
    let program = format!("{windir}\\System32\\WindowsPowerShell\\v1.0\\powershell.exe");
    let mut line = format!("\"{program}\"");
    for arg in ["-NoProfile", "-Command", command] {
        push_arg(&mut line, arg);
    }
    let nothing = File::open("NUL").map_err(|e| format!("could not open NUL: {e}"))?;
    SetHandleInformation(nothing.as_raw_handle(), HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
    let (out_read, out_write) = output_pipe()?;
    let (err_read, err_write) = output_pipe()?;

    let mut on_desktop = wide(&format!("WinSta0\\{DESKTOP}"));
    let mut si: StartupInfoW = zeroed();
    si.cb = size_of::<StartupInfoW>() as u32;
    si.desktop = on_desktop.as_mut_ptr();
    si.flags = STARTF_FORCEOFFFEEDBACK | STARTF_USESTDHANDLES;
    si.std_input = nothing.as_raw_handle();
    si.std_output = out_write.as_raw_handle();
    si.std_error = err_write.as_raw_handle();
    let (program, mut line, folder) = (wide(&program), wide(&line), wide(folder));
    let mut pi: ProcessInformation = zeroed();
    {
        // The job is taken while the Agent screen is held, so a stop cannot close it meanwhile.
        let device = DEVICE.lock().map_err(|_| STOPPED.to_string())?;
        let Some(job) = device.as_ref().map(|up| up.job as Handle) else {
            return Err("the Agent screen is not started".to_string());
        };
        let env = fresh_environment();
        let flags = CREATE_NO_WINDOW | if env.is_null() { 0 } else { CREATE_UNICODE_ENVIRONMENT };
        let ok = CreateProcessW(program.as_ptr(), line.as_mut_ptr(), null_mut(), null_mut(), 1, flags, env,
                                folder.as_ptr(), &mut si, &mut pi);
        let error = std::io::Error::last_os_error();
        if !env.is_null() {
            DestroyEnvironmentBlock(env);
        }
        if ok == 0 {
            return Err(format!("PowerShell did not start on the second desktop: {error}"));
        }
        put_in_job(job, pi.process, "the shell");
    }
    CloseHandle(pi.thread);
    drop((nothing, out_write, err_write)); // the shell has its own: the pipes end when it ends

    let (out, out_reader) = read_all(out_read);
    let (err, err_reader) = read_all(err_read);
    let start = Instant::now();
    let (mut seen, mut last_output) = (0, start);
    let ended = loop {
        let exited = WaitForSingleObject(pi.process, 100) == WAIT_OBJECT_0;
        let size = out.lock().unwrap().len() + err.lock().unwrap().len();
        if size != seen {
            (seen, last_output) = (size, Instant::now());
        }
        if exited {
            let mut code = 0u32;
            GetExitCodeProcess(pi.process, &mut code);
            break Ended::Exited(code);
        }
        let ended = if start.elapsed() > RUN_TIMEOUT {
            Ended::TimedOut
        } else if last_output.elapsed() > RUN_IDLE {
            Ended::Idle
        } else {
            continue;
        };
        // The shell with everything it started, as on your desktop (kill_tree in coder/sandbox/service.rs).
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pi.process_id.to_string()])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        TerminateProcess(pi.process, 1);
        break ended;
    };
    CloseHandle(pi.process);
    // A program it started can keep the pipes open: the rest is waited for half a second at most.
    let deadline = Instant::now() + Duration::from_millis(500);
    while !(out_reader.is_finished() && err_reader.is_finished()) && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    let taken = |got: &Arc<Mutex<Vec<u8>>>| std::mem::take(&mut *got.lock().unwrap());
    Ok((taken(&out), taken(&err), ended, pi.process_id))
}

/// Output as the shell on your desktop reads it: UTF-8 (a bad byte becomes
/// U+FFFD), every line end as "\n".
fn decoded(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n").replace('\r', "\n")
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
        return Err(failed("the Agent screen is not started".to_string()));
    };
    py.detach(move || -> Reply {
        let (tell, told) = channel();
        asks.send((what, tell)).map_err(|_| STOPPED.to_string())?;
        match told.recv_timeout(ASK_TIMEOUT) {
            Ok(reply) => reply,
            Err(RecvTimeoutError::Timeout) => Err(format!("the Agent screen did not answer in {} s", ASK_TIMEOUT.as_secs())),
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
#[doc = "Show a picture (a JPEG file) as the second desktop's wallpaper, in place of the\n\
user's own: a window of the app's over each monitor there, under every app. One that\n\
already shows stays. The user's own wallpaper setting is not touched."]
fn wallpaper(py: Python<'_>, file: String) -> PyResult<()> {
    py.detach(move || unsafe { show_wallpaper(&file) }).map_err(failed)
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
#[doc = "Run a PowerShell command on the second desktop, in a folder, as the shell tool runs\n\
one on your desktop: what it starts opens there. The coder's sandbox's result:\n\
{\"success\", \"stdout\", \"stderr\", \"returncode\"}; ended after 10 minutes, \"timeout\";\n\
ended after a minute with no output, \"error\": \"input_required\"; each with \"message\"\n\
and \"last_output\". Always \"pid\": the shell's process id."]
fn run<'py>(py: Python<'py>, command: String, folder: String) -> PyResult<Bound<'py, PyDict>> {
    let (out, err, ended, shell) = py.detach(move || unsafe { run_on_desktop(&command, &folder) }).map_err(failed)?;
    let (stdout, stderr) = (decoded(&out), decoded(&err));
    let result = PyDict::new(py);
    result.set_item("pid", shell)?;
    result.set_item("success", matches!(ended, Ended::Exited(0)))?;
    if let Ended::Exited(code) = ended {
        result.set_item("returncode", code)?;
    } else {
        if let Ended::TimedOut = ended {
            result.set_item("timeout", true)?;
            result.set_item("message", "Command timed out after 10 minutes")?;
        } else {
            result.set_item("error", "input_required")?;
            result.set_item("message", "Process idle for 60s, likely waiting for input")?;
        }
        // its last 200 characters
        let both = format!("{stdout}{stderr}");
        let from = both.char_indices().rev().nth(199).map_or(0, |(i, _)| i);
        result.set_item("last_output", both[from..].trim())?;
    }
    result.set_item("stdout", stdout)?;
    result.set_item("stderr", stderr)?;
    Ok(result)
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

/// Fills the agent_screen part of the module with the functions above.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(start, m)?)?;
    m.add_function(wrap_pyfunction!(wallpaper, m)?)?;
    m.add_function(wrap_pyfunction!(shot, m)?)?;
    m.add_function(wrap_pyfunction!(launch, m)?)?;
    m.add_function(wrap_pyfunction!(run, m)?)?;
    m.add_function(wrap_pyfunction!(running, m)?)?;
    m.add_function(wrap_pyfunction!(stop, m)?)?;
    Ok(())
}

