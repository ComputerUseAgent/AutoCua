//! Agent screen: a display of its own for the agent, inside your own Mac session.
//!
//! macOS takes it for a real monitor: it has its own menu bar, wallpaper and
//! Space, and windows live on it. No screen shows it. It is seen in the
//! pictures this program takes and in the viewer window it opens.
//!
//! Shared with your main screen: the same user, files, internet, installed
//! apps and clipboard, and the ONE pointer and the ONE keyboard focus macOS
//! has for all its displays. Its own: its picture and the windows on it. So
//! nothing on it may come in front of your apps, and the agent's input may
//! not use your pointer or your keyboard.
//!
//! Your pointer cannot stay on it. The display sits corner to corner with
//! your main screen, so the two touch at one point only (for its first
//! moments it is at the right edge of your screen). And a fence stands at its
//! border for as long as it is there, on any Mac and with any screens: a
//! pointer that gets onto it, by your hand through that corner or put there
//! by a program, is back on your own screen at once, at the place of the
//! border it ran into, as at the edge of a screen with nothing behind it (see
//! "the fence"; on a Mac with no screen of yours there is nowhere to put it
//! back to). macOS takes the display away when this program ends, however it
//! ends.
//!
//! Apps: a NEW copy is started hidden, its windows are moved onto the display
//! through Accessibility, then it is shown. A file is handed to it after
//! that. Seen with Calculator, TextEdit, Dictionary and Font Book: no window
//! of theirs was on your screen at any moment and none was in front. A
//! watcher looks for both, and the report of --shot says what it saw.
//!   - A later window that is no document (About, Settings, a dialog, a
//!     notice) comes up on your screen first: macOS puts it there. The app
//!     tells of it the moment it is made, and it is moved at once. Seen with
//!     21 kinds of windows: 0 to 0.05 seconds on your screen, a Save or Open
//!     window 0.1. The same for a program the app starts, or has macOS open
//!     (a picture from the browser's list of downloads, in Preview): it is
//!     the agent's from then on, and its window was on your screen for 0.03
//!     to 0.13 seconds. See "the windows that come later".
//!   - A window its app hides from Accessibility cannot be moved: it stays
//!     where it came up (seen with a window made that way for the test).
//!   - What macOS itself asks (may this app read your Downloads folder?) comes
//!     up on your screen and stays there: it is a question to you.
//!   - The file is handed over with an Apple event, which macOS allows per
//!     app (Automation). It is never asked for: where it is not allowed, the
//!     file goes with the start, and the app's window is on your screen for
//!     under 0.1 seconds first (seen with Preview).
//!   - Each started app has an icon in your Dock while it runs, and shares
//!     the saved settings and the list of recent documents of the copy you
//!     run yourself.
//!   - A browser built on Chromium (Brave, Chrome, Edge) is started on a
//!     profile folder of its own, ~/Library/Application Support/Mac_CUA/
//!     profiles/<its name>, kept between runs: it knows nothing of the copy
//!     you use. Seen with Brave, with your Brave closed: when it starts it
//!     is in front of your apps for about 0.09 seconds, then your app has
//!     the front back. No window of it was seen on your screen. Not tried:
//!     with your own Brave open, and Chrome or Edge.
//!   - The other apps built on Chromium (Electron apps such as Cursor, web
//!     apps made by a browser) are refused for now: a new copy would use the
//!     profile of your copy.
//!   - However this program ends, every app it started ends too: a guard
//!     process ends them when the program is killed (seen with kill -9).
//!     Work in them that was not saved is dropped.
//!
//! This file only makes the Agent screen: the display, the apps on it, its
//! pictures and the viewer. What the controller's tools do on it (clicks,
//! keys, typed text, the scan) is not in this file: as on Windows, each tool
//! does it in its own file under AutoCua/mac.
//!
//! The agent's mouse is not in this file either. macOS has one real pointer
//! and it stays with you, so the agent's own is only drawn, and the app
//! draws it, as on Windows: AutoCua/agent_screen/mac/service.py puts it into
//! the app's live views, where the controller's click sends it. The
//! pictures this program takes and sends have no mouse in them.
//!
//! Good to know, all seen on this Mac:
//!   - The display counts as an external monitor: on power with the lid
//!     closed, the Mac stays awake while this program runs.
//!   - While the viewer window or --serve runs, macOS shows its purple screen
//!     recording sign in your menu bar.
//!   - Two runs of the same program file at once get no pictures (seen).
//!     Two copies of the file run side by side (seen): a second run at the
//!     same time needs a copy of the file of its own.
//!   - The menu bar macOS draws on the display shows the menus of one of
//!     your apps, never those of an app on it: the app that was in front
//!     when the display came on (seen: it kept that app's menus while
//!     other apps of yours were in front, and while apps of the agent had
//!     their windows on the display). So every picture this program takes
//!     gets the display's own bar: the name and the menus of the app on
//!     top of it, and Finder's when it shows only its desktop (see "the
//!     menu bar"). It is in the pictures only: on the display itself
//!     macOS's bar stays, so a click at a menu in a picture would meet the
//!     menu of your app there. An app's menu has to be opened through
//!     Accessibility on that app. A bar the numbers were not measured for
//!     is left as macOS drew it, and the reason is said once: one with a
//!     ground of its own, one that is not 30 points high, one where your
//!     menus reach the signs on the right.
//!   - Not run with your screen locked: Accessibility gives nothing back then.
//!
//! RAM: the apps use what they use anywhere (seen: Calculator about 50 MB,
//! TextEdit about 54 MB). This program holds about 100 MB with its viewer
//! window open, its guard about 2 MB.
//!
//! Permissions, for the app this runs in (Terminal, VS Code, AutoCua), in
//! System Settings > Privacy & Security: Screen Recording for the pictures,
//! Accessibility for moving windows. It never asks for one: it says in
//! words what is missing. The fence needs none of its own: where macOS does
//! not let this program listen to the mouse, it looks at the pointer about a
//! hundred times a second.
//!
//! It stands on parts of macOS that Apple does not document or wants
//! replaced, so a later macOS can change them: CGVirtualDisplay, the old
//! NSWorkspace start calls, CGDisplayCreateImage and CGWindowListCreateImage.
//! Each is named where it is used. Checked on macOS 27.0.1, Apple Silicon.
//!
//! Standalone: this one file, the Rust standard library and macOS's own
//! frameworks. No crates, no cargo, no Python. macOS only.
//!
//! Build, from the root of the checkout:
//!     mkdir -p AutoCua/agent_screen/mac/build
//!     rustc --edition 2021 -O AutoCua/agent_screen/mac/Mac_CUA.rs -o AutoCua/agent_screen/mac/build/Mac_CUA
//!
//! Run:
//!     AutoCua/agent_screen/mac/build/Mac_CUA
//!         Make the Agent screen, start Calculator on it, and show it live
//!         in a window on your screen. Closing the window ends everything
//!         that runs on it. NOT RUN YET with the window in front: so far it
//!         was only opened with --back.
//!     AutoCua/agent_screen/mac/build/Mac_CUA --shot shot.png
//!         The same, but save one screenshot of it, print a report and exit.
//!     AutoCua/agent_screen/mac/build/Mac_CUA --serve
//!         For another program. No app and no window: every new picture of
//!         it goes out on stdout, and a line "run APP" on stdin starts APP
//!         on it. Every order is answered. It ends when stdin closes. The
//!         messages are those of Win_CUA.rs.
//!
//!     --run APP     start APP on it instead of Calculator: its name or the
//!                   path of its .app (can repeat)
//!     --wait SEC    seconds the apps get before --shot (default 3)
//!     --size WxH    its size in points (default: the size of your main screen)
//!     --retina      two pixels a point, as on a Retina screen
//!     --display ID  use a display that is on already instead of making one
//!     --back        open the viewer window behind your other windows: it
//!                   then takes nothing from the app in front (seen)
//!
//! Every picture given as a file name only goes, for now, to the debug folder
//! at the root of the checkout: --shot shot.png saves debug/shot.png there.

#![allow(non_snake_case)] // the file keeps the name of the Windows one beside it

use std::cell::RefCell;
use std::ffi::{c_char, c_void, CStr, CString};
use std::io::{BufRead, Read, Seek, SeekFrom, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

const NAME: &str = "AutoCua Agent screen"; // its name in System Settings > Displays
const FRAME_INTERVAL: Duration = Duration::from_millis(250); // between two pictures for the viewer
const WATCHED_INTERVAL: Duration = Duration::from_millis(40); // the same while --serve's pictures are watched as a film
/// The word this program is started with a second time, to be the guard of its apps.
const GUARD_WORD: &str = "--guard";

const USAGE: &str = "Agent screen: a display of its own for the agent.

Mac_CUA [--shot PNG] [--run APP] [--wait SEC] [--serve]
        [--size WxH] [--retina] [--display ID] [--back]

  --shot PNG       save one screenshot and exit
  --run APP        app to start on it, by its name or the path of its .app (can repeat)
  --wait SEC       seconds before --shot (default 3)
  --serve          for another program: pictures out on stdout, \"run APP\" lines in on stdin
  --size WxH       its size in points (default: the size of your main screen)
  --retina         two pixels a point
  --display ID     use a display that is on already instead of making one
  --back           open the live window behind your other windows

A picture given as a file name only is saved in the debug folder at the root.";

/// Any Objective-C or Core Foundation object.
type Id = *mut c_void;
/// What a step gives back: its result, or what went wrong, in words.
type Res<T> = Result<T, String>;

const UTF8: u32 = 0x0800_0100; // kCFStringEncodingUTF8
const FOR_THIS_PROGRAM: u32 = 0; // kCGConfigureForAppOnly: the arrangement ends with the program
// NSWorkspaceLaunchWithoutAddingToRecents, WithoutActivation, NewInstance and AndHide
const START_HIDDEN: usize = 0x100 | 0x200 | 0x8_0000 | 0x10_0000;
const ON_SCREEN_ONLY: u32 = 1; // kCGWindowListOptionOnScreenOnly
const ALL_WINDOWS: u32 = 0; // kCGWindowListOptionAll: also those on show nowhere
const THIS_WINDOW: u32 = 8; // kCGWindowListOptionIncludingWindow
const BELOW_WINDOW: u32 = 4; // kCGWindowListOptionOnScreenBelowWindow
const DISPLAYS_PIXELS: u32 = 8; // kCGWindowImageBestResolution: as many pixels a point as the display has
const SYSTEM_FONT: u32 = 2; // kCTFontUIFontSystem
const BOLD_SYSTEM_FONT: u32 = 3; // kCTFontUIFontEmphasizedSystem
const NO_DESKTOP: u32 = 16; // kCGWindowListExcludeDesktopElements
const SKYLIGHT: &str = "/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight";
const RTLD_LAZY: i32 = 1;
const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void; // "look in everything that is loaded"

// Signals as signal.h numbers them, and SIG_IGN.
const SIGHUP: i32 = 1;
const SIGINT: i32 = 2; // Ctrl+C in the terminal
const SIGKILL: i32 = 9;
const SIGTERM: i32 = 15; // "kill"
const SIGUSR1: i32 = 30; // --serve: the pictures are watched as a film
const SIGUSR2: i32 = 31; // --serve: they are not any more
const IGNORE: usize = 1;
const WRITE_ONLY: i32 = 1; // O_WRONLY

// What the kernel says about a process, as libproc.h and sys/proc.h number it.
const PROCESS_INFO: i32 = 3; // PROC_PIDTBSDINFO
const USE_V2: i32 = 2; // RUSAGE_INFO_V2
const ZOMBIE: u32 = 5; // SZOMB: ended, and not yet collected by its parent
const NO_SUCH_GROUP: i32 = 3; // ESRCH

// The Apple event "open these documents", as AppleEvents.h spells it.
const CORE_EVENT: u32 = 0x6165_7674; // 'aevt', kCoreEventClass
const OPEN_DOCUMENTS: u32 = 0x6F64_6F63; // 'odoc', kAEOpenDocuments
const DIRECT_OBJECT: u32 = 0x2D2D_2D2D; // '----', keyDirectObject
const GET_LINK: u32 = 0x4755_524C; // 'GURL': kInternetEventClass and kAEGetURL, "open this link"
const SEND_AND_GO_ON: usize = 0x1 | 0x10 | 0x1000; // NSAppleEventSendNoReply, NeverInteract and DontRecord
const NO_SUCH_PROCESS: i32 = -600; // procNotFound

// Accessibility's value kinds (AXValueType), CFNumber's (CFNumberType), and two of its errors.
const AX_POINT: u32 = 1;
const AX_SIZE: u32 = 2;
const NUMBER_I64: isize = 4;
// How a CGImage keeps its pixels, as CGImage.h numbers it.
const ALPHA_MASK: u32 = 0x1F; // kCGBitmapAlphaInfoMask
const ALPHA_FIRST_PREMULTIPLIED: u32 = 2; // kCGImageAlphaPremultipliedFirst
const ALPHA_FIRST: u32 = 4; // kCGImageAlphaFirst
const ALPHA_SKIPPED_FIRST: u32 = 6; // kCGImageAlphaNoneSkipFirst
const FLOAT_COMPONENTS: u32 = 0x100; // kCGBitmapFloatComponents
const ORDER_MASK: u32 = 0x7000; // kCGBitmapByteOrderMask
const ORDER_32_LITTLE: u32 = 0x2000; // kCGBitmapByteOrder32Little
/// In memory: blue, green, red, alpha, the colours already multiplied by alpha.
const BGRA: u32 = ORDER_32_LITTLE | ALPHA_FIRST_PREMULTIPLIED;
// AppKit's numbers, as its headers have them.
const POLICY_REGULAR: isize = 0; // NSApplicationActivationPolicyRegular: a Dock icon and a menu bar
const POLICY_ACCESSORY: isize = 1; // NSApplicationActivationPolicyAccessory: neither of the two
const WINDOW_STYLE: usize = 1 | 2 | 4 | 8; // titled, closable, miniaturizable, resizable
const BUFFERED: usize = 2; // NSBackingStoreBuffered
const TERMINATE_CANCEL: usize = 0; // NSTerminateCancel
const EVENT_APPLICATION_DEFINED: usize = 15; // NSEventTypeApplicationDefined

const AGENT_VENDOR: u32 = 0xAC0A; // the maker's number the Agent screen says it has: no real monitor has it
const SERIAL_TRIES: u32 = 8; // so many serial numbers are tried for a new Agent screen (`make_display`)
// The fence listens to these: the mouse moved, with a button held or not (kCGEventMouseMoved 5,
// Left, Right and OtherMouseDragged 6, 7, 27), and a button went down or up (1 to 4, 25, 26).
const MOUSE_EVENTS: u64 = 1 << 5 | 1 << 6 | 1 << 7 | 1 << 27 | 1 << 1 | 1 << 2 | 1 << 3 | 1 << 4 | 1 << 25 | 1 << 26;
const SESSION_TAP: u32 = 1; // kCGSessionEventTap: where the events come into your login session
const HEAD_INSERT: u32 = 0; // kCGHeadInsertEventTap
const LISTEN_ONLY: u32 = 1; // kCGEventTapOptionListenOnly: the events go on untouched, and never wait for this program
const TAP_OFF_BY_TIMEOUT: u32 = 0xFFFF_FFFE; // kCGEventTapDisabledByTimeout: macOS switched the listening off
const TAP_OFF_BY_INPUT: u32 = 0xFFFF_FFFF; // kCGEventTapDisabledByUserInput
const RUN_LOOP_FINISHED: i32 = 1; // kCFRunLoopRunFinished: the run loop had nothing to wait for
const RUN_LOOP_HANDLED: i32 = 4; // kCFRunLoopRunHandledSource: something came in
const QOS_USER_INTERACTIVE: u32 = 0x21; // QOS_CLASS_USER_INTERACTIVE: the work a person waits for, like the pointer's own

// macOS's own structs, field for field as its headers lay them out.

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
struct Point {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Size {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect {
    origin: Point,
    size: Size,
}

/// ProcessSerialNumber: the older name macOS has for a running app. The
/// event records are addressed with it.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Serial {
    high: u32,
    low: u32,
}

/// proc_bsdinfo: what the kernel keeps about one process.
#[repr(C)]
#[allow(dead_code)]
struct ProcessInfo {
    flags: u32,
    status: u32,
    exit_status: u32,
    pid: u32,
    parent: u32,
    user_and_group_ids: [u32; 6],
    reserved: u32,
    short_name: [u8; 16],
    name: [u8; 32],
    open_files: u32,
    group: u32,
    job_count: u32,
    terminal: u32,
    terminal_group: u32,
    nice: i32,
    born_seconds: u64,
    born_microseconds: u64,
}

/// rusage_info_v2: what a process has used so far. Only its RAM is read.
#[repr(C)]
#[allow(dead_code)]
struct ResourceUse {
    uuid: [u8; 16],
    user_time: u64,
    system_time: u64,
    idle_wakeups: u64,
    interrupt_wakeups: u64,
    pageins: u64,
    wired_size: u64,
    resident_size: u64,
    footprint: u64, // ri_phys_footprint
    start_time: u64,
    exit_time: u64,
    of_its_children: [u64; 6],
    disk_read: u64,
    disk_written: u64,
}

#[link(name = "objc")]
extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Id;
    /// Never called as it stands: `msg!` gives it the type of the method first.
    fn objc_msgSend();
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
    fn objc_allocateClassPair(superclass: Id, name: *const c_char, extra_bytes: usize) -> Id;
    fn objc_registerClassPair(class: Id);
    /// `method` is one of the viewer's methods, as the one type the runtime takes them all in.
    fn class_addMethod(class: Id, name: Id, method: unsafe extern "C" fn(), types: *const c_char) -> bool;
}

// NSArray, NSWorkspace and NSWindow live in these two: named here so they are loaded.
#[link(name = "Foundation", kind = "framework")]
extern "C" {}

#[link(name = "AppKit", kind = "framework")]
extern "C" {}

// CALayer and CATransaction live here.
#[link(name = "QuartzCore", kind = "framework")]
extern "C" {
    #[link_name = "kCAGravityResizeAspect"]
    static KEEP_SHAPE: Id;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFStringCreateWithBytes(alloc: *const c_void, bytes: *const u8, len: isize, encoding: u32,
                               external: u8) -> Id;
    fn CFURLCreateFromFileSystemRepresentation(alloc: *const c_void, path: *const u8, len: isize,
                                               is_folder: u8) -> Id;
    fn CFRelease(object: *const c_void);
    fn CFRetain(object: *const c_void) -> Id;
    fn CFEqual(a: *const c_void, b: *const c_void) -> u8;
    fn CFGetTypeID(object: *const c_void) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFBooleanGetTypeID() -> usize;
    fn CFArrayGetTypeID() -> usize;
    fn CFArrayGetCount(array: Id) -> isize;
    fn CFArrayGetValueAtIndex(array: Id, index: isize) -> Id;
    fn CFDictionaryGetValue(dictionary: Id, key: *const c_void) -> Id;
    fn CFNumberGetValue(number: Id, kind: isize, value: *mut c_void) -> u8;
    fn CFBooleanGetValue(boolean: Id) -> u8;
    #[link_name = "kCFBooleanFalse"]
    static FALSE: Id;
    fn CFDataCreate(alloc: *const c_void, bytes: *const u8, len: isize) -> Id;
    fn CFDataGetLength(data: Id) -> isize;
    fn CFDataGetBytePtr(data: Id) -> *const u8;
    fn CFRunLoopRunInMode(mode: Id, seconds: f64, return_after_one: u8) -> i32;
    fn CFRunLoopGetCurrent() -> Id;
    fn CFRunLoopAddSource(run_loop: Id, source: Id, mode: Id);
    fn CFMachPortCreateRunLoopSource(alloc: *const c_void, port: Id, order: isize) -> Id;
    #[link_name = "kCFRunLoopDefaultMode"]
    static RUN_LOOP_DEFAULT_MODE: Id;
    #[link_name = "kCFRunLoopCommonModes"]
    static RUN_LOOP_COMMON_MODES: Id;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGMainDisplayID() -> u32;
    fn CGGetOnlineDisplayList(max: u32, ids: *mut u32, count: *mut u32) -> i32;
    fn CGDisplayBounds(display: u32) -> Rect;
    fn CGDisplaySerialNumber(display: u32) -> u32;
    fn CGBeginDisplayConfiguration(config: *mut Id) -> i32;
    fn CGConfigureDisplayOrigin(config: Id, display: u32, x: i32, y: i32) -> i32;
    fn CGCompleteDisplayConfiguration(config: Id, option: u32) -> i32;
    fn CGCancelDisplayConfiguration(config: Id) -> i32;
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGSessionCopyCurrentDictionary() -> Id;
    fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> Id;
    fn CGWindowListCreate(option: u32, relative_to: u32) -> Id;
    fn CGRectMakeWithDictionaryRepresentation(dictionary: Id, rect: *mut Rect) -> bool;
    #[link_name = "kCGWindowNumber"]
    static WINDOW_NUMBER: Id;
    #[link_name = "kCGWindowOwnerPID"]
    static WINDOW_OWNER_PID: Id;
    #[link_name = "kCGWindowOwnerName"]
    static WINDOW_OWNER_NAME: Id;
    #[link_name = "kCGWindowName"]
    static WINDOW_NAME: Id;
    #[link_name = "kCGWindowLayer"]
    static WINDOW_LAYER: Id;
    #[link_name = "kCGWindowBounds"]
    static WINDOW_BOUNDS: Id;

    fn CGDisplayCreateImage(display: u32) -> Id;
    fn CGWindowListCreateImage(bounds: Rect, option: u32, window: u32, image_option: u32) -> Id;
    fn CGImageGetWidth(image: Id) -> usize;
    fn CGImageGetHeight(image: Id) -> usize;
    fn CGImageGetBitsPerComponent(image: Id) -> usize;
    fn CGImageGetBitsPerPixel(image: Id) -> usize;
    fn CGImageGetBytesPerRow(image: Id) -> usize;
    fn CGImageGetBitmapInfo(image: Id) -> u32;
    fn CGImageGetColorSpace(image: Id) -> Id;
    fn CGImageGetDataProvider(image: Id) -> Id;
    fn CGImageCreate(width: usize, height: usize, bits_per_component: usize, bits_per_pixel: usize,
                     bytes_per_row: usize, space: Id, bitmap_info: u32, provider: Id, decode: *const f64,
                     interpolate: bool, intent: i32) -> Id;
    fn CGImageRelease(image: Id);
    fn CGDataProviderCopyData(provider: Id) -> Id;
    fn CGDataProviderCreateWithCFData(data: Id) -> Id;
    fn CGColorSpaceCreateDeviceRGB() -> Id;
    fn CGBitmapContextCreate(data: *mut c_void, width: usize, height: usize, bits_per_component: usize,
                             bytes_per_row: usize, space: Id, bitmap_info: u32) -> Id;
    fn CGContextDrawImage(context: Id, rect: Rect, image: Id);
    fn CGContextScaleCTM(context: Id, x: f64, y: f64);
    fn CGContextSetRGBFillColor(context: Id, red: f64, green: f64, blue: f64, alpha: f64);
    fn CGContextSetTextPosition(context: Id, x: f64, y: f64);

    fn CGEventCreate(source: Id) -> Id;
    fn CGEventGetLocation(event: Id) -> Point;

    // The fence: which display is whose, listening to the mouse, and putting the pointer back.
    fn CGDisplayIsOnline(display: u32) -> i32;
    fn CGDisplayVendorNumber(display: u32) -> u32;
    /// Whether macOS lets this program listen to events. It only answers: it never asks you.
    fn CGPreflightListenEventAccess() -> bool;
    fn CGEventTapCreate(tap: u32, place: u32, options: u32, events: u64, callback: PointerEvent,
                        info: *mut c_void) -> Id;
    fn CGEventTapEnable(tap: Id, enable: bool);
    fn CGEventTapIsEnabled(tap: Id) -> bool;
    fn CGWarpMouseCursorPosition(to: Point) -> i32;
    fn CGAssociateMouseAndMouseCursorPosition(connected: i32) -> i32;
}

/// CGEventTapCallBack: what macOS calls with each event the fence listens to.
type PointerEvent = unsafe extern "C" fn(proxy: *mut c_void, kind: u32, event: Id, info: *mut c_void) -> Id;

// The letters of the Agent screen's own menu bar are written with these.
#[link(name = "CoreText", kind = "framework")]
extern "C" {
    fn CTFontCreateUIFontForLanguage(kind: u32, size: f64, language: Id) -> Id;
    fn CTLineCreateWithAttributedString(text: Id) -> Id;
    fn CTLineGetTypographicBounds(line: Id, ascent: *mut f64, descent: *mut f64, leading: *mut f64) -> f64;
    fn CTLineDraw(line: Id, context: Id);
    #[link_name = "kCTFontAttributeName"]
    static FONT: Id;
    #[link_name = "kCTForegroundColorFromContextAttributeName"]
    static COLOUR_OF_CANVAS: Id;
}

// Accessibility: how the windows of a started app are found and moved onto the display.
#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXUIElementIsAttributeSettable(element: Id, attribute: Id, settable: *mut u8) -> i32;
    fn AXUIElementCreateApplication(pid: i32) -> Id;
    fn AXUIElementCopyAttributeValue(element: Id, attribute: Id, value: *mut Id) -> i32;
    fn AXUIElementSetAttributeValue(element: Id, attribute: Id, value: Id) -> i32;
    fn AXUIElementSetMessagingTimeout(element: Id, seconds: f32) -> i32;
    fn AXUIElementPerformAction(element: Id, action: Id) -> i32;
    fn AXUIElementGetPid(element: Id, pid: *mut i32) -> i32;
    fn AXObserverCreate(pid: i32, callback: WindowCame, observer: *mut Id) -> i32;
    fn AXObserverAddNotification(observer: Id, element: Id, notification: Id, info: *mut c_void) -> i32;
    fn AXObserverGetRunLoopSource(observer: Id) -> Id;
    fn AXValueCreate(kind: u32, value: *const c_void) -> Id;
    fn AXValueGetValue(value: Id, kind: u32, out: *mut c_void) -> u8;
    fn AXValueGetTypeID() -> usize;
}

/// AXObserverCallback: what macOS calls when an app tells of a new window.
type WindowCame = unsafe extern "C" fn(observer: Id, window: Id, what: Id, info: *mut c_void);

#[link(name = "CoreServices", kind = "framework")]
extern "C" {
    /// Whether this program may send an Apple event to a process. With 0 as
    /// the last value it only answers and never puts a question to you.
    fn AEDeterminePermissionToAutomateTarget(target: *const c_void, event_class: u32, event_id: u32, ask: u8) -> i32;
}

#[link(name = "ImageIO", kind = "framework")]
extern "C" {
    fn CGImageDestinationCreateWithURL(url: Id, kind: Id, count: usize, options: Id) -> Id;
    fn CGImageDestinationAddImage(destination: Id, image: Id, properties: Id);
    fn CGImageDestinationFinalize(destination: Id) -> bool;
}

// libSystem, which every Mac program has loaded: libdispatch, dyld, libproc and signals.
extern "C" {
    fn dispatch_queue_create(label: *const c_char, attributes: *const c_void) -> Id;
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn proc_listallpids(buffer: *mut c_void, size: i32) -> i32;
    fn proc_pidinfo(pid: i32, flavor: i32, arg: u64, buffer: *mut c_void, size: i32) -> i32;
    fn proc_pidpath(pid: i32, buffer: *mut c_void, size: u32) -> i32;
    /// Its buffer is a rusage_info_t *: the address of one of the rusage_info structs.
    fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut *mut c_void) -> i32;
    fn kill(pid: i32, signal: i32) -> i32;
    /// The same for every process of a group. Signal 0 sends nothing: it asks whether the group has a process.
    fn killpg(group: i32, signal: i32) -> i32;
    /// The handler is a function that takes the signal's number, or SIG_IGN, which is the number 1.
    /// Gives back the handler the signal had before.
    fn signal(signal: i32, handler: usize) -> usize;
    /// int open(const char *, int, ...): the third is only read when a file is made.
    fn open(path: *const c_char, flags: i32, ...) -> i32;
    fn dup2(from: i32, to: i32) -> i32;
    fn close(file: i32) -> i32;
    /// How soon macOS runs this thread when others want the processor too.
    fn pthread_set_qos_class_self_np(class: u32, relative_priority: i32) -> i32;
}

/// OSStatus GetProcessPID(const ProcessSerialNumber *, pid_t *)
type PidOfSerial = unsafe extern "C" fn(*const Serial, *mut i32) -> i32;
/// OSStatus GetProcessForPID(pid_t, ProcessSerialNumber *)
type SerialOfPid = unsafe extern "C" fn(i32, *mut Serial) -> i32;
/// CFDictionaryRef ProcessInformationCopyDictionary(const ProcessSerialNumber *, UInt32): what macOS keeps about an app.
type AboutProcess = unsafe extern "C" fn(*const Serial, u32) -> Id;
/// OSStatus SLPSGetKeyFocusProcess(ProcessSerialNumber *, Boolean *). The second is one byte
/// that it always writes (read in its machine code on macOS 27.0.1), so it is never given
/// null. It gets four bytes of room here.
type KeyFocusProcess = unsafe extern "C" fn(*mut Serial, *mut u32) -> i32;
/// OSStatus _SLPSGetFrontProcess(ProcessSerialNumber *)
type FrontProcess = unsafe extern "C" fn(*mut Serial) -> i32;
/// OSStatus _SLPSSetFrontProcessWithOptions(const ProcessSerialNumber *, CGWindowID, uint32_t). With
/// 0x200 (kCPSUserGenerated) and no window the app comes in front, and none of its windows is raised.
type SetFrontProcess = unsafe extern "C" fn(*const Serial, u32, u32) -> i32;
/// pid_t responsibility_get_pid_responsible_for_pid(pid_t): the app macOS holds responsible for a process.
type ResponsibleFor = unsafe extern "C" fn(i32) -> i32;
/// int SLSMainConnectionID(void): what the window server knows this program by.
type Connection = unsafe extern "C" fn() -> i32;
/// CFArrayRef SLSCopySpacesForWindows(int, int, CFArrayRef): the desktops these windows are on. 7: any, up or not.
type DesktopsOf = unsafe extern "C" fn(i32, i32, Id) -> Id;
/// AXError _AXUIElementGetWindow(AXUIElementRef, CGWindowID *): the window server's id of a window Accessibility gave.
type WindowOfElement = unsafe extern "C" fn(Id, *mut u32) -> i32;

// ---------------------------------------------------------------- small helpers

/// Send an Objective-C message: `msg!(what it gives back; object, "name:", value => its type)`.
/// objc_msgSend has to be called as a function of exactly the method's own
/// type, so each use gives it that type first.
macro_rules! msg {
    ($ret:ty; $object:expr, $name:expr $(, $value:expr => $kind:ty)*) => {{
        let call: unsafe extern "C" fn(Id, Id $(, $kind)*) -> $ret =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        call($object, selector($name) $(, $value)*)
    }};
}

/// The name of a method, as Objective-C knows it.
unsafe fn selector(name: &str) -> Id {
    let name = CString::new(name).unwrap_or_default();
    sel_registerName(name.as_ptr())
}

/// A class by its name. Null when this macOS has none of that name.
unsafe fn class(name: &str) -> Id {
    let name = CString::new(name).unwrap_or_default();
    objc_getClass(name.as_ptr())
}

/// A new object of a class, made with alloc and init. The caller releases it.
unsafe fn new_object(of: &str) -> Id {
    msg!(Id; msg!(Id; class(of), "alloc"), "init")
}

/// A Rust string as a CFString, which is an NSString too. The caller releases it.
unsafe fn cf_string(text: &str) -> Id {
    CFStringCreateWithBytes(null(), text.as_ptr(), text.len() as isize, UTF8, 0)
}

/// An NSString as a Rust string.
unsafe fn rust_string(text: Id) -> String {
    if text.is_null() {
        return String::new();
    }
    let bytes = msg!(*const c_char; text, "UTF8String");
    if bytes.is_null() { String::new() } else { CStr::from_ptr(bytes).to_string_lossy().into_owned() }
}

/// Let macOS deliver what waits for this thread, for that many seconds.
unsafe fn pump(seconds: f64) {
    CFRunLoopRunInMode(RUN_LOOP_DEFAULT_MODE, seconds.max(0.0).min(86400.0), 0);
}

/// Text in quotes, for the reports.
fn quote(text: &str) -> String {
    format!("'{text}'")
}

fn sleep(seconds: f64) {
    thread::sleep(Duration::from_secs_f64(seconds.max(0.0).min(86400.0)));
}

/// A Core Foundation object this program owns: given back to macOS when dropped.
struct Cf(Id);

impl Drop for Cf {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) }
        }
    }
}

/// A private function of macOS by its name. None when this macOS has none
/// of that name. SkyLight, the framework under CoreGraphics, is loaded first.
unsafe fn private_function(name: &str) -> Option<*mut c_void> {
    let path = CString::new(SKYLIGHT).unwrap_or_default();
    dlopen(path.as_ptr(), RTLD_LAZY);
    let name = CString::new(name).unwrap_or_default();
    let found = dlsym(RTLD_DEFAULT, name.as_ptr());
    if found.is_null() { None } else { Some(found) }
}

/// Ctrl+C in the terminal, "kill", or the terminal's window closed: this program then ends
/// its apps and lets the display go.
static INTERRUPTED: AtomicBool = AtomicBool::new(false);

/// What Ctrl+C, "kill" and a closed terminal window run in this program: it raises the flag.
/// After a closed terminal window (SIGHUP) nothing takes what the program prints, and a
/// print that fails breaks the thread that prints. Seen: the program ended with two
/// panics, and only the guard ended its apps. So from then on what it prints goes nowhere.
unsafe extern "C" fn interrupted(signal: i32) {
    INTERRUPTED.store(true, Ordering::SeqCst);
    if signal == SIGHUP {
        let nowhere = open(b"/dev/null\0".as_ptr() as *const c_char, WRITE_ONLY);
        if nowhere >= 0 {
            dup2(nowhere, 1);
            dup2(nowhere, 2);
            close(nowhere);
        }
    }
}

/// --serve: the program that reads the pictures shows them big, as a film (the app's live view).
/// The pictures are then taken WATCHED_INTERVAL apart, not only when one is asked for (`ASKED`).
static WATCHED: AtomicBool = AtomicBool::new(false);

/// --serve: how many pictures were asked for with the order `shot`. While nobody watches, a picture
/// is taken only then. Each picture has macOS check this program's right to take pictures (tccd,
/// syspolicyd, trustd and replayd): at four a second that was about 10% of one core, for as long
/// as the Agent screen was there, between runs too (measured 2026-12-19).
static ASKED: Mutex<u64> = Mutex::new(0);
/// Wakes the frame loop when a picture is asked for.
static ASK: Condvar = Condvar::new();
/// How long the order `shot` waits for its picture to be taken and sent.
const SHOT_WAIT: Duration = Duration::from_secs(3);

/// What SIGUSR1 and SIGUSR2 run in this program with --serve: the first says the pictures are
/// watched as a film, the second that they are not any more. A signal and not an order on stdin:
/// an order waits until the one before it is done (a long text being typed), and this must not.
unsafe extern "C" fn watched(signal: i32) {
    WATCHED.store(signal == SIGUSR1, Ordering::SeqCst);
}

/// What is said when the flag ended a run. Such a run ends with code 1 in every mode.
const STOPPED: &str = "stopped by Ctrl+C or kill";

/// Where a picture is saved. A name with a folder is used as it is. A file
/// name only goes, for now, to the debug folder at the root of the checkout:
/// the first folder above this program that holds AutoCua/agent_screen. When
/// the program is not inside a checkout, to a debug folder beside it.
fn picture_path(name: &str) -> Res<PathBuf> {
    let given = Path::new(name);
    if given.file_name().is_none() {
        return Err(format!("{} is not a file name for a picture", quote(name)));
    }
    if given.components().count() > 1 {
        return Ok(given.to_path_buf());
    }
    let exe = std::env::current_exe().map_err(|e| format!("could not find this program's folder: {e}"))?;
    let beside = exe.parent().unwrap_or(Path::new("."));
    let root = beside.ancestors().find(|folder| folder.join("AutoCua").join("agent_screen").is_dir());
    let debug = root.unwrap_or(beside).join("debug");
    std::fs::create_dir_all(&debug).map_err(|e| format!("could not make {}: {e}", debug.display()))?;
    Ok(debug.join(given))
}

// ---------------------------------------------------------------- the display

/// The Agent screen. macOS keeps it while `object` lives, and takes it away
/// when this program ends, however it ends (Ctrl+C, a crash).
struct Display {
    object: Id,
    id: u32,
}

impl Drop for Display {
    fn drop(&mut self) {
        // The fence goes first: it stands around this display only.
        let _ = FENCED.compare_exchange(self.id, 0, Ordering::SeqCst, Ordering::SeqCst);
        unsafe { msg!((); self.object, "release") }
    }
}

/// The ids of the displays macOS has now, real and not.
unsafe fn displays() -> Vec<u32> {
    let mut ids = [0u32; 32];
    let mut count = 0u32;
    CGGetOnlineDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count);
    ids[..(count as usize).min(ids.len())].to_vec()
}

/// The serial number a new Agent screen gets: the lowest that no Agent
/// screen that is on has. So it is 1 at every start: macOS knows the monitor
/// again, and keeps the one colour profile it made for it the first time. A
/// second program at the same time gets 2. (With the process id as the
/// number, every start was a monitor macOS had never seen, and each left a
/// profile file in /Library/ColorSync/Profiles/Displays: 328 of them, seen.)
unsafe fn free_serial() -> u32 {
    let taken: Vec<u32> = displays().into_iter().filter(|id| CGDisplayVendorNumber(*id) == AGENT_VENDOR)
        .map(|id| CGDisplaySerialNumber(id)).collect();
    (1..).find(|serial| !taken.contains(serial)).unwrap_or(1)
}

/// Make the Agent screen: `width` by `height` points, and with `retina`
/// two pixels to a point. It is there for the rest of macOS a moment later,
/// to the right of the main screen until `place_at_corner` moves it.
unsafe fn make_display(width: u32, height: u32, retina: bool) -> Res<Display> {
    for needed in ["CGVirtualDisplay", "CGVirtualDisplayDescriptor", "CGVirtualDisplaySettings",
                   "CGVirtualDisplayMode"] {
        if class(needed).is_null() {
            return Err(format!("this macOS has no {needed}: it cannot make the Agent screen this way"));
        }
    }
    let scale = if retina { 2 } else { 1 };

    // What the monitor says about itself, as a real one does over its cable.
    let about = new_object("CGVirtualDisplayDescriptor");
    let name = cf_string(NAME);
    msg!((); about, "setName:", name => Id);
    CFRelease(name);
    msg!((); about, "setMaxPixelsWide:", width * scale => u32);
    msg!((); about, "setMaxPixelsHigh:", height * scale => u32);
    // its size on a desk, at 110 points an inch like an ordinary monitor
    let millimeters = Size { width: width as f64 * 25.4 / 110.0, height: height as f64 * 25.4 / 110.0 };
    msg!((); about, "setSizeInMillimeters:", millimeters => Size);
    msg!((); about, "setVendorID:", AGENT_VENDOR => u32);
    msg!((); about, "setProductID:", 0xC0A1u32 => u32);
    let queue = dispatch_queue_create(b"autocua.second.display\0".as_ptr() as *const c_char, null());
    msg!((); about, "setQueue:", queue => Id);

    // Its serial number: see `free_serial`. With the number of an Agent screen that is on,
    // macOS makes no display (seen). Two programs started in the same moment both find the
    // same number free: so the next ones are tried.
    let first = free_serial();
    let mut object: Id = null_mut();
    for serial in first..first + SERIAL_TRIES {
        msg!((); about, "setSerialNum:", serial => u32);
        object = msg!(Id; msg!(Id; class("CGVirtualDisplay"), "alloc"), "initWithDescriptor:", about => Id);
        if !object.is_null() {
            break;
        }
    }
    msg!((); about, "release");
    if object.is_null() {
        return Err("macOS did not make the Agent screen".to_string());
    }
    let display = Display { object, id: msg!(u32; object, "displayID") };
    // Before it comes on: for its first moments it is at the right edge of your screen.
    fence_up(display.id);

    // The one picture size it offers, 60 times a second.
    let mode = msg!(Id; msg!(Id; class("CGVirtualDisplayMode"), "alloc"), "initWithWidth:height:refreshRate:",
                    width => u32, height => u32, 60.0 => f64);
    let settings = new_object("CGVirtualDisplaySettings");
    msg!((); settings, "setHiDPI:", retina as u32 => u32);
    msg!((); settings, "setModes:", msg!(Id; class("NSArray"), "arrayWithObject:", mode => Id) => Id);
    let applied = msg!(bool; object, "applySettings:", settings => Id);
    msg!((); settings, "release");
    msg!((); mode, "release");
    if !applied {
        return Err(format!("macOS did not take {width}x{height} for the Agent screen"));
    }

    let deadline = Instant::now() + Duration::from_secs(10);
    while !displays().contains(&display.id) {
        if Instant::now() >= deadline {
            return Err("the Agent screen did not come on".to_string());
        }
        pump(0.05);
    }
    Ok(display)
}

/// Put the Agent screen's top left on the main screen's bottom right. The
/// two then touch at one point only, and a pointer that runs into the edge
/// of the main screen stays on the main screen. Through that one point, and
/// wherever macOS puts the display when the corner is taken, the pointer
/// could still get onto it: that is what the fence is for.
unsafe fn place_at_corner(display: u32) -> Res<()> {
    let main = CGDisplayBounds(CGMainDisplayID());
    let (x, y) = ((main.origin.x + main.size.width) as i32, (main.origin.y + main.size.height) as i32);
    let mut config: Id = null_mut();
    if CGBeginDisplayConfiguration(&mut config) != 0 {
        return Err("macOS did not let the Agent screen be moved".to_string());
    }
    if CGConfigureDisplayOrigin(config, display, x, y) != 0 {
        CGCancelDisplayConfiguration(config);
        return Err("macOS did not let the Agent screen be moved".to_string());
    }
    if CGCompleteDisplayConfiguration(config, FOR_THIS_PROGRAM) != 0 {
        return Err("macOS did not move the Agent screen".to_string());
    }
    pump(0.3); // the move reaches the rest of macOS
    // macOS may put a display somewhere else than it was asked to ("as close as possible",
    // its header says), so the place is read back.
    let now = CGDisplayBounds(display).origin;
    if now.x != x as f64 || now.y != y as f64 {
        return Err(format!("macOS put the Agent screen at {:.0},{:.0}, not at the corner {x},{y} it was asked for",
                           now.x, now.y));
    }
    Ok(())
}

/// A display's place among the screens and its size, in points: "1470x956 at 1470,956".
unsafe fn place_of(display: u32) -> String {
    let b = CGDisplayBounds(display);
    format!("{:.0}x{:.0} at {:.0},{:.0}", b.size.width, b.size.height, b.origin.x, b.origin.y)
}

/// The display to work on: the one --display names, or a new one of this
/// program's own. A new one is given back too: macOS keeps it while that lives.
unsafe fn open_display(args: &Args) -> Res<(u32, Option<Display>)> {
    if let Some(id) = args.display {
        if !displays().contains(&id) {
            let on: Vec<String> = displays().iter().map(|id| id.to_string()).collect();
            return Err(format!("there is no display {id}: the displays that are on are {}", on.join(", ")));
        }
        if id == CGMainDisplayID() {
            return Err(format!("display {id} is your main screen: the agent's windows would be among yours"));
        }
        return Ok((id, None));
    }
    let main = CGDisplayBounds(CGMainDisplayID());
    let (width, height) = args.size.unwrap_or((main.size.width as u32, main.size.height as u32));
    let display = make_display(width, height, args.retina)?;
    if let Err(e) = place_at_corner(display.id) {
        eprintln!("{e}: it stays where macOS put it, and the fence alone keeps your pointer off it");
    }
    Ok((display.id, Some(display)))
}

// ---------------------------------------------------------------- the fence

/// The Agent screen the fence stands around: its id, and 0 while there is none.
static FENCED: AtomicU32 = AtomicU32::new(0);

/// What the fence keeps from one look to the next.
struct Fence {
    /// Where your pointer last was on a screen of yours.
    last: Option<Point>,
    /// Your screens (`your_screens`), and when macOS gave them.
    yours: Vec<Rect>,
    asked: Option<Instant>,
    /// When the fence went up.
    up: Option<Instant>,
}

static FENCE: Mutex<Fence> = Mutex::new(Fence { last: None, yours: Vec::new(), asked: None, up: None });
/// The fence's listening to the mouse, null while it has none.
static TAP: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
/// Whether the fence's thread runs: one for the whole program.
static FENCE_RUNS: AtomicBool = AtomicBool::new(false);

const FENCE_CHECK: f64 = 0.1; // seconds between two looks at the pointer while the mouse is listened to
const FENCE_LOOK: f64 = 1.0 / 120.0; // the same where macOS does not let this program listen
/// The display's first moments: this long after the fence goes up. The display comes on
/// within 10 seconds or not at all (`make_display`), and gets its place right after. macOS
/// is busy then with putting it among the screens, and the mouse's events reach this program
/// 15 to 150 thousandths of a second late (measured): so the pointer is looked at every
/// FENCE_LOOK seconds besides.
const FENCE_FIRST: Duration = Duration::from_secs(12);
/// Your screens are asked from macOS again when the answer is this old: a mouse sends up
/// to a thousand events a second, and the question takes 30 millionths of a second for
/// each screen.
const FENCE_SCREENS_KEPT: Duration = Duration::from_millis(100);

/// Where a pointer that is on the Agent screen at `at` goes back to: the
/// point nearest to it on the screen of yours it was on last (`last`). So
/// it stops at the border it ran into and slides along it, as at the edge of
/// a screen with nothing behind it, and a corner of your screen stays a
/// corner (your hot corners work). When that screen is not known or is gone,
/// the nearest point on any screen of yours. None when you have no screen.
fn back_on_yours(at: Point, last: Option<Point>, yours: &[Rect]) -> Option<Point> {
    let nearest = |screen: &Rect| Point {
        x: at.x.max(screen.origin.x).min(screen.origin.x + screen.size.width - 1.0),
        y: at.y.max(screen.origin.y).min(screen.origin.y + screen.size.height - 1.0),
    };
    let far = |point: &Point| (point.x - at.x).powi(2) + (point.y - at.y).powi(2);
    let was_on = last.and_then(|last| yours.iter().find(|screen| holds(screen, last.x, last.y)));
    match was_on {
        Some(screen) => Some(nearest(screen)),
        None => yours.iter().map(nearest).min_by(|a, b| far(a).total_cmp(&far(b))),
    }
}

/// The place of the Agent screen the fence stands around, while it is on.
unsafe fn fenced() -> Option<Rect> {
    let display = FENCED.load(Ordering::SeqCst);
    if display == 0 || CGDisplayIsOnline(display) == 0 {
        return None;
    }
    let place = CGDisplayBounds(display);
    if place.size.width < 1.0 || place.size.height < 1.0 { None } else { Some(place) }
}

/// Your screens now: every display but the fenced one, and but the Agent
/// screen of another copy of this program (known by its maker's number).
unsafe fn your_screens() -> Vec<Rect> {
    let fenced = FENCED.load(Ordering::SeqCst);
    let yours = displays().into_iter().filter(|id| *id != fenced && CGDisplayVendorNumber(*id) != AGENT_VENDOR);
    yours.map(|id| CGDisplayBounds(id)).filter(|place| place.size.width >= 1.0 && place.size.height >= 1.0).collect()
}

/// One look of the fence, with your pointer at `at`. On a screen of yours
/// nothing is done but to keep the place. On no screen of yours it is on the
/// Agent screen, and is put back on yours (`back_on_yours`) at once. Your
/// screens are asked from macOS (FENCE_SCREENS_KEPT), and asked again before
/// the pointer is moved: so the fence holds wherever the displays are, also
/// when a screen is plugged in or taken away, or changes its size, while the
/// Agent screen is on.
unsafe fn fence(at: Point) {
    if FENCED.load(Ordering::SeqCst) == 0 {
        return;
    }
    let mut known = FENCE.lock().unwrap_or_else(|broken| broken.into_inner());
    let on = |screens: &[Rect]| screens.iter().any(|screen| holds(screen, at.x, at.y));
    let kept = known.asked.is_some_and(|asked| asked.elapsed() < FENCE_SCREENS_KEPT);
    if kept && on(&known.yours) {
        known.last = Some(at);
        return;
    }
    known.yours = your_screens();
    known.asked = Some(Instant::now());
    if on(&known.yours) {
        known.last = Some(at);
        return;
    }
    // On no screen of yours: on the Agent screen. Only when macOS gives a place for the
    // Agent screen and the pointer is not there, it is somewhere this program does not know
    // (the Agent screen of another copy, which has its own fence), and is left alone. No
    // place counts as "on it": in the display's first moments macOS gives this program none
    // yet, up to 40 thousandths of a second after your pointer can be on it (measured).
    if fenced().is_some_and(|place| !holds(&place, at.x, at.y)) {
        return;
    }
    let Some(back) = back_on_yours(at, known.last, &known.yours) else { return };
    CGWarpMouseCursorPosition(back);
    // macOS can hold the pointer still for a quarter second after it was put somewhere. This
    // call is how programs that put it somewhere keep macOS from that. (Not measured here:
    // only a real mouse shows it.)
    CGAssociateMouseAndMouseCursorPosition(1);
    known.last = Some(back);
}

/// What macOS calls with each mouse event while the fence listens: one look
/// at where your pointer is now. Not at the place the event names: an event
/// handed to one app (a click of the agent's on the Agent screen) names a
/// place where your pointer is not. The fence only listens (LISTEN_ONLY):
/// what this gives back is not used, and your events never wait for it.
unsafe extern "C" fn pointer_event(_proxy: *mut c_void, kind: u32, event: Id, _info: *mut c_void) -> Id {
    if kind == TAP_OFF_BY_TIMEOUT || kind == TAP_OFF_BY_INPUT {
        // macOS switched the listening off: on again.
        let tap = TAP.load(Ordering::SeqCst);
        if !tap.is_null() {
            CGEventTapEnable(tap, true);
        }
    } else {
        fence(pointer());
    }
    event
}

/// The fence's thread, for as long as this program runs. Where macOS lets
/// this program listen to the mouse without asking you, every move of the
/// pointer is one look, the moment it is made, and the pointer is looked at
/// every FENCE_CHECK seconds besides: a program can put it somewhere with no
/// event, and a display can be moved under it. Elsewhere, while macOS has
/// the listening switched off, and in the display's first moments
/// (FENCE_FIRST), it is looked at every FENCE_LOOK seconds. While there is
/// no Agent screen a look does nothing.
unsafe fn fence_loop() {
    // As quick as your pointer itself, also on a busy Mac: a look is very little work.
    pthread_set_qos_class_self_np(QOS_USER_INTERACTIVE, 0);
    let mut tap: Id = null_mut();
    if CGPreflightListenEventAccess() {
        tap = CGEventTapCreate(SESSION_TAP, HEAD_INSERT, LISTEN_ONLY, MOUSE_EVENTS, pointer_event, null_mut());
    }
    if !tap.is_null() {
        let source = CFMachPortCreateRunLoopSource(null(), tap, 0);
        if source.is_null() {
            CFRelease(tap);
            tap = null_mut();
        } else {
            TAP.store(tap, Ordering::SeqCst);
            CFRunLoopAddSource(CFRunLoopGetCurrent(), source, RUN_LOOP_COMMON_MODES);
            CFRelease(source); // the run loop keeps it
            CGEventTapEnable(tap, true);
        }
    }
    loop {
        let pool = objc_autoreleasePoolPush();
        if !tap.is_null() && !CGEventTapIsEnabled(tap) {
            CGEventTapEnable(tap, true); // macOS switched the listening off: on again
        }
        let listens = !tap.is_null() && CGEventTapIsEnabled(tap);
        let first = FENCE.lock().unwrap_or_else(|broken| broken.into_inner()).up.is_some_and(|up| up.elapsed() < FENCE_FIRST);
        let wait = if listens && !first { FENCE_CHECK } else { FENCE_LOOK };
        // The mouse's events come in here, each one a look (`pointer_event`).
        if tap.is_null() || CFRunLoopRunInMode(RUN_LOOP_DEFAULT_MODE, wait, 0) == RUN_LOOP_FINISHED {
            sleep(wait);
        }
        fence(pointer());
        objc_autoreleasePoolPop(pool);
    }
}

/// Put the fence up around the Agent screen `display`: from now on your
/// pointer cannot stay on it. Called before the display comes on.
unsafe fn fence_up(display: u32) {
    *FENCE.lock().unwrap_or_else(|broken| broken.into_inner()) =
        Fence { last: Some(pointer()), yours: Vec::new(), asked: None, up: Some(Instant::now()) };
    FENCED.store(display, Ordering::SeqCst);
    if !FENCE_RUNS.swap(true, Ordering::SeqCst) {
        thread::spawn(|| unsafe { fence_loop() });
    }
}

// ---------------------------------------------------------------- the apps

/// What a started app is told on its command line: settings for this one
/// run, none of them is saved. No windows of its last run. An empty document
/// instead of the Open panel, which would show the names of your files. And
/// every new document as a tab of the window the app has: a new window comes
/// up on your screen (seen), a tab comes up where its window is.
const APP_SETTINGS: [&str; 6] = ["-ApplePersistenceIgnoreState", "YES",
                                 "-NSShowAppCentricOpenPanelInsteadOfUntitledFile", "NO",
                                 "-AppleWindowTabbingMode", "always"];

/// Where an app given by its name is looked for, in this order.
const APP_FOLDERS: [&str; 5] = ["/System/Applications", "/System/Applications/Utilities", "/Applications",
                                "/Applications/Utilities", "~/Applications"];

const WINDOW_WAIT: f64 = 10.0; // seconds a started app gets to make its first window
const MENU_BAR: f64 = 40.0; // the room a window is left at the top of the display, for its menu bar
const WATCH_EVERY: f64 = 0.1; // seconds between two rounds of the watcher
const NEW_FOR: f64 = 3.0; // seconds a new window is looked after: its app may put it somewhere else once more
const MOVED_LOOK: f64 = 0.02; // seconds until a window that was just moved is looked at again
const JUST_STARTED: f64 = 2.0; // seconds a program is so new that macOS may not know yet who opened it
const MENU_BAR_SIGNS: i32 = 25; // kCGStatusWindowLevel: the layer of the signs at the right of the menu bar
const INSISTS: f64 = 0.5; // an app that is in front again this many seconds after it was sent back does it by itself
const SENT_BACK: u32 = 3; // times in a row it is only sent back: from then on it is hidden for a while

/// One process for good: its id and the moment it was born. macOS gives the
/// id of an ended process to a later one, so a signal is only sent after the
/// two have been checked together.
#[derive(Clone, Copy, PartialEq)]
struct Process {
    pid: i32,
    born: (u64, u64),
}

/// What the kernel keeps about a process. None when there is none of that id.
unsafe fn process_info(pid: i32) -> Option<ProcessInfo> {
    let mut info: ProcessInfo = std::mem::zeroed();
    let size = std::mem::size_of::<ProcessInfo>() as i32;
    if proc_pidinfo(pid, PROCESS_INFO, 0, &mut info as *mut ProcessInfo as *mut c_void, size) != size {
        return None;
    }
    Some(info)
}

/// The process that has this id now. None when none has, or it has ended.
unsafe fn process(pid: i32) -> Option<Process> {
    let info = process_info(pid)?;
    if info.status == ZOMBIE { None } else { Some(Process { pid, born: (info.born_seconds, info.born_microseconds) }) }
}

/// Whether that very process still runs.
unsafe fn alive(known: &Process) -> bool {
    process(known.pid) == Some(*known)
}

/// A process's name, for the reports.
unsafe fn process_name(pid: i32) -> String {
    let Some(info) = process_info(pid) else { return format!("process {pid}") };
    let name = if info.name[0] != 0 { &info.name[..] } else { &info.short_name[..] };
    let end = name.iter().position(|&byte| byte == 0).unwrap_or(name.len());
    String::from_utf8_lossy(&name[..end]).into_owned()
}

/// The ids of all processes that run now.
unsafe fn all_processes() -> Vec<i32> {
    let mut pids = vec![0i32; proc_listallpids(null_mut(), 0).max(0) as usize + 256];
    let count = proc_listallpids(pids.as_mut_ptr() as *mut c_void, (pids.len() * 4) as i32);
    pids.truncate(count.max(0) as usize);
    pids
}

/// What processes started themselves, and what that started in turn: every
/// process that descends from one of `roots`, by parent id. An Electron
/// app's helpers are found this way. The helpers macOS itself starts for an
/// app (XPC services) are not: their parent is launchd.
unsafe fn descendants(roots: &[i32]) -> Vec<i32> {
    let parents: Vec<(i32, i32)> = all_processes().iter()
        .filter_map(|&pid| Some((pid, process_info(pid)?.parent as i32))).collect();
    let (mut found, mut next) = (Vec::new(), roots.to_vec());
    while let Some(parent) = next.pop() {
        for &(pid, of) in &parents {
            if of == parent && !found.contains(&pid) && !roots.contains(&pid) {
                found.push(pid);
                next.push(pid);
            }
        }
    }
    found
}

/// The helpers macOS started for apps: the processes whose parent is launchd
/// and for which macOS holds one of `apps` responsible. They are what
/// `descendants` misses. Empty when this macOS does not say.
unsafe fn helpers(apps: &[i32]) -> Vec<i32> {
    let Some(ask) = private_function("responsibility_get_pid_responsible_for_pid") else { return Vec::new() };
    let ask = std::mem::transmute::<*mut c_void, ResponsibleFor>(ask);
    all_processes().into_iter().filter(|&pid| !apps.contains(&pid) && apps.contains(&ask(pid))
        && process_info(pid).is_some_and(|info| info.parent == 1)).collect()
}

/// A process's RAM in MB: its physical footprint, the number Activity Monitor
/// shows as Memory. None when macOS does not say.
unsafe fn footprint_mb(pid: i32) -> Option<f64> {
    let mut used: ResourceUse = std::mem::zeroed();
    if proc_pid_rusage(pid, USE_V2, &mut used as *mut ResourceUse as *mut *mut c_void) != 0 {
        return None;
    }
    Some(used.footprint as f64 / 1048576.0)
}

/// End processes and what they started: each is asked to end (SIGTERM), and
/// what is still there a second later is killed (SIGKILL). An ordinary Mac
/// app goes at once when asked, with no question about unsaved work. True
/// when nothing is left.
unsafe fn end_processes(roots: &[Process]) -> bool {
    let mut all: Vec<Process> = roots.iter().copied().filter(|root| alive(root)).collect();
    let pids: Vec<i32> = all.iter().map(|root| root.pid).collect();
    all.extend(descendants(&pids).into_iter().filter_map(|pid| process(pid)));
    for how in [SIGTERM, SIGKILL] {
        for one in &all {
            if alive(one) {
                kill(one.pid, how);
            }
        }
        let deadline = Instant::now() + Duration::from_secs(1);
        while all.iter().any(|one| alive(one)) {
            if Instant::now() >= deadline {
                break;
            }
            sleep(0.01);
        }
    }
    !all.iter().any(|one| alive(one))
}

/// The pipe to the guard: every process id written into it is one the guard
/// ends when the pipe closes. macOS closes it when this program is gone.
static GUARD: Mutex<Option<ChildStdin>> = Mutex::new(None);

/// Held while a start is in flight: from before the launch call until the new process id
/// has reached the guard. The watcher takes it before it ends the apps on Ctrl+C or kill.
/// Without it an app could be running, hidden, that neither the watcher nor the guard knows.
/// It is always the first lock taken: nothing waits for it while holding APPS or GUARD.
static STARTING: Mutex<()> = Mutex::new(());

/// Start the guard: this same program once more, with the one word
/// GUARD_WORD. macOS has no job object that ends the apps with the program
/// that started them, so a second small process does it. It holds the read
/// end of a pipe and this program the write end. However this program ends
/// (Ctrl+C, kill -9, a crash), macOS closes the pipe and the guard ends the
/// apps. It is in a process group of its own, so a Ctrl+C in the terminal
/// does not reach it. Call it first thing: `start` calls it too.
fn start_guard() -> Res<()> {
    let mut guard = GUARD.lock().unwrap();
    if guard.is_some() {
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| format!("could not find this program's own file: {e}"))?;
    let mut child = Command::new(exe).arg(GUARD_WORD).stdin(Stdio::piped()).stdout(Stdio::null())
        .stderr(Stdio::null()).process_group(0).spawn()
        .map_err(|e| format!("could not start the guard that ends the apps: {e}"))?;
    *guard = child.stdin.take();
    Ok(())
}

/// Tell the guard about a process this program started.
fn tell_guard(pid: i32) {
    let told = match GUARD.lock().unwrap().as_mut() {
        Some(pipe) => writeln!(pipe, "{pid}").is_ok(),
        None => false,
    };
    if !told {
        eprintln!("process {pid} has no guard: it will not end by itself if this program is killed");
    }
}

/// The guard's whole life, when this program was started with GUARD_WORD:
/// read process ids from the pipe until it closes, then end them and what
/// they started. It uses none of macOS's frameworks, so it is no app, has no
/// Dock icon and holds about 2 MB. Seen: after kill -9 of the starter,
/// Calculator and TextEdit were gone within 40 ms, and the helpers macOS had
/// started for them went by themselves.
fn guard() -> ! {
    unsafe {
        for stay_for in [SIGHUP, SIGINT, SIGTERM] {
            signal(stay_for, IGNORE);
        }
    }
    let mut known: Vec<Process> = Vec::new();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if let Some(process) = line.trim().parse().ok().and_then(|pid| unsafe { process(pid) }) {
            known.push(process);
        }
    }
    unsafe { end_processes(&known) };
    std::process::exit(0)
}

/// How far a started app has come.
#[derive(Clone, Copy, PartialEq)]
enum Stage {
    /// `start` is still busy with it.
    Starting,
    /// It made no window in time: it stays hidden until it has one.
    Hidden,
    /// Its windows are on the display.
    Shown,
    /// It came in front of your apps and was hidden: it is shown again,
    /// behind your apps, once your app has the front back (`look`).
    Returning,
    /// It is with you, on your screen, until the order `back` (`send_away`):
    /// in front there and with your keyboard it is where it should be.
    WithYou,
}

/// One app this program started.
#[derive(Clone)]
struct App {
    process: Process,
    name: String,
    stage: Stage,
    /// When it last came in front of your apps, or was shown again after that.
    back: Option<Instant>,
    /// How many times in a row it came in front again right after that.
    again: u32,
}

/// The apps this program started, in the order they were started.
static APPS: Mutex<Vec<App>> = Mutex::new(Vec::new());

/// What the watcher saw that should never be seen, and how many times.
static SEEN: Mutex<Vec<(String, u32)>> = Mutex::new(Vec::new());

/// How many rounds the watcher still does 10 ms apart, see `expect_window`.
static QUICK_ROUNDS: AtomicU32 = AtomicU32::new(0);

fn started_apps() -> Vec<App> {
    APPS.lock().unwrap().clone()
}

fn set_stage(pid: i32, stage: Stage) {
    if let Some(app) = APPS.lock().unwrap().iter_mut().rev().find(|app| app.process.pid == pid) {
        app.stage = stage;
    }
}

/// The folder of an app given by its name ("Calculator", "Font Book") or by
/// the path of its .app.
fn app_path(app: &str) -> Res<PathBuf> {
    if app.contains('/') {
        let path = PathBuf::from(app);
        let is_app = path.is_dir() && path.extension().is_some_and(|ending| ending == "app");
        return if is_app { Ok(path) } else { Err(format!("there is no app at {}", quote(app))) };
    }
    let file = if app.ends_with(".app") { app.to_string() } else { format!("{app}.app") };
    let home = std::env::var("HOME").unwrap_or_default();
    APP_FOLDERS.iter().map(|folder| Path::new(&folder.replacen('~', &home, 1)).join(&file)).find(|path| path.is_dir())
        .ok_or(format!("there is no app named {}: looked in {}", quote(app), APP_FOLDERS.join(", ")))
}

/// Whether an app is built on Chromium: a browser of that family, an
/// Electron app, or a web app made by such a browser. Its folder then holds
/// the browser engine as a framework named "... Framework.framework" (seen
/// in Brave, Edge, Cursor, Claude and GitHub Desktop, and in none of Apple's
/// own apps). A web app has no such folder: its program is app_mode_loader,
/// which loads your browser and hands the start to it (seen on the disk, in
/// a web app made by Chrome). Asked of the disk, not of the app. Of these
/// only Brave was started in the tests, see `is_browser`.
fn is_chromium(app: &Path) -> bool {
    if app.join("Contents/MacOS/app_mode_loader").exists() {
        return true;
    }
    let Ok(frameworks) = std::fs::read_dir(app.join("Contents/Frameworks")) else { return false };
    frameworks.flatten().any(|entry| entry.file_name().to_string_lossy().ends_with(" Framework.framework"))
}

/// Whether an app is a browser built from Chromium itself (Brave, Chrome,
/// Edge, Chromium): its engine is then a framework named after its own
/// program, "Brave Browser Framework.framework" for the program "Brave
/// Browser" (seen on the disk, in Brave and in Chrome). Such a browser takes
/// its profile folder on its command line. The engine of an Electron app is
/// "Electron Framework" whatever the app is called (seen on the disk, in
/// Cursor and Claude), and a web app has none: neither is a browser here.
fn is_browser(app: &Path) -> bool {
    let Ok(programs) = std::fs::read_dir(app.join("Contents/MacOS")) else { return false };
    programs.flatten().any(|program| {
        let engine = format!("{} Framework.framework", program.file_name().to_string_lossy());
        app.join("Contents/Frameworks").join(engine).is_dir()
    })
}

/// Where the browsers started here keep their profiles: one folder per
/// browser in it, named as the browser.
const PROFILES: &str = "Library/Application Support/Mac_CUA/profiles";

/// What a started browser is told besides its profile folder: no pages of a
/// first run, no question about the default browser, and no "restore pages"
/// bubble after a run that was ended with its browser open.
const BROWSER_SWITCHES: [&str; 3] = ["--no-first-run", "--no-default-browser-check", "--hide-crash-restore-bubble"];

/// The profile folder of a browser started here, made when it is not there.
/// It is the browser's own and never the one of the copy you use, so the two
/// know nothing of each other: not your tabs, your history or your logins.
/// It is kept between runs: what the agent signed in to stays signed in.
fn profile_folder(name: &str) -> Res<PathBuf> {
    let home = std::env::var("HOME").map_err(|_| "there is no home folder (HOME is not set)".to_string())?;
    let folder = Path::new(&home).join(PROFILES).join(name);
    std::fs::create_dir_all(&folder).map_err(|e| format!("the folder {} could not be made: {e}", folder.display()))?;
    Ok(folder)
}

/// What a started app is told on its command line. A Cocoa app reads
/// APP_SETTINGS as settings. An app built on Chromium would take "YES", "NO"
/// and "always" for pages or files to open: a browser gets its profile
/// folder and BROWSER_SWITCHES instead.
fn start_words(app: &Path) -> Res<Vec<String>> {
    if !is_chromium(app) {
        return Ok(APP_SETTINGS.iter().map(|word| word.to_string()).collect());
    }
    if !is_browser(app) {
        return Ok(Vec::new()); // not reached: `start` refuses such an app
    }
    let name = app.file_stem().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let mut words = vec![format!("--user-data-dir={}", profile_folder(&name)?.display())];
    words.extend(BROWSER_SWITCHES.iter().map(|word| word.to_string()));
    Ok(words)
}

/// Start a NEW copy of an app hidden and in the background, with files to
/// open or none. Gives its process id. A hidden app makes its windows but
/// macOS shows none of them, on any display. These two NSWorkspace calls are
/// old ones Apple wants replaced, but they give the process back at once and
/// need no block, and their hide option does hide (seen). With a file it
/// does not hold: an app shows itself for a document, and its window is on
/// show on your screen until it is moved (seen, also with the new call
/// NSWorkspaceOpenConfiguration and hides). So `start` gives no file to the
/// start when it can hand the files over later.
unsafe fn launch_hidden(app: &Path, files: &[PathBuf], links: &[String], more: &[String]) -> Res<i32> {
    let url_of = |path: &Path| {
        let text = Cf(cf_string(&path.to_string_lossy()));
        msg!(Id; class("NSURL"), "fileURLWithPath:", text.0 => Id)
    };
    let mut urls: Vec<Id> = files.iter().map(|file| url_of(file)).collect();
    for link in links {
        let text = Cf(cf_string(link));
        let url = msg!(Id; class("NSURL"), "URLWithString:", text.0 => Id);
        if url.is_null() {
            return Err(format!("{} is no link", quote(link)));
        }
        urls.push(url);
    }
    // its own words first, then the ones it was given (the words after --args of `open`)
    let settings: Vec<Cf> = start_words(app)?.iter().chain(more).map(|word| Cf(cf_string(word))).collect();
    let words: Vec<Id> = settings.iter().map(|word| word.0).collect();
    let arguments = msg!(Id; class("NSArray"), "arrayWithObjects:count:", words.as_ptr() => *const Id,
                         words.len() => usize);
    let (options, key) = (new_object("NSMutableDictionary"), Cf(cf_string("NSWorkspaceLaunchConfigurationArguments")));
    msg!((); options, "setObject:forKey:", arguments => Id, key.0 => Id);
    let workspace = msg!(Id; class("NSWorkspace"), "sharedWorkspace");
    let mut error: Id = null_mut();
    let running = if urls.is_empty() {
        msg!(Id; workspace, "launchApplicationAtURL:options:configuration:error:", url_of(app) => Id,
             START_HIDDEN => usize, options => Id, &mut error => *mut Id)
    } else {
        let urls = msg!(Id; class("NSArray"), "arrayWithObjects:count:", urls.as_ptr() => *const Id,
                        urls.len() => usize);
        msg!(Id; workspace, "openURLs:withApplicationAtURL:options:configuration:error:", urls => Id,
             url_of(app) => Id, START_HIDDEN => usize, options => Id, &mut error => *mut Id)
    };
    msg!((); options, "release");
    if running.is_null() {
        let why = if error.is_null() { String::new() } else { rust_string(msg!(Id; error, "localizedDescription")) };
        return Err(format!("{} did not start: {why}", app.display()));
    }
    Ok(msg!(i32; running, "processIdentifier"))
}

/// The moment now, as the kernel stamps the birth of a process: seconds and
/// microseconds of the clock.
fn clock() -> (u64, u64) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    (now.as_secs(), now.subsec_micros() as u64)
}

/// Start a hidden copy and make sure it is a new process, born after the
/// call. Some apps keep to one copy, and macOS may then give back the copy
/// that runs already: yours. That one is left alone: it is not moved, and it
/// is not told to the guard, which would end it. Seen: a new copy was born
/// 6 to 10 ms after the call. No app that keeps to one copy was started in
/// the tests.
unsafe fn launch_new(app: &Path, files: &[PathBuf], links: &[String], more: &[String], name: &str) -> Res<Process> {
    let _in_flight = STARTING.lock().unwrap(); // until the guard knows the new process, see STARTING
    let before = clock();
    let pid = launch_hidden(app, files, links, more)?;
    let Some(started) = process(pid) else { return Err(format!("{name} ended as soon as it started")) };
    if started.born < before {
        return Err(format!("{name} was not started: it keeps to one copy, and that copy runs already \
                            (process {pid}). It was left alone."));
    }
    tell_guard(pid);
    Ok(started)
}

/// Whether this program may hand files to a running app with an Apple
/// event, as things are. macOS keeps that permission per app (Privacy &
/// Security > Automation). It is only read here: you are never asked.
/// Seen: allowed for TextEdit, not allowed for Preview (error -1744).
unsafe fn may_hand_files(pid: i32) -> bool {
    may_send(pid, CORE_EVENT, OPEN_DOCUMENTS)
}

/// The same for what is to be handed over: files are one Apple event ("open
/// these documents") and links another ("open this link"), and macOS says
/// yes or no to each. Only the ones that would be sent are asked about.
unsafe fn may_hand(pid: i32, files: &[PathBuf], links: &[String]) -> bool {
    (files.is_empty() || may_hand_files(pid)) && (links.is_empty() || may_send(pid, GET_LINK, GET_LINK))
}

/// Whether this program may send one Apple event (its class and its id) to
/// a running app, as things are. Only read: you are never asked.
unsafe fn may_send(pid: i32, event_class: u32, event_id: u32) -> bool {
    let to = msg!(Id; class("NSAppleEventDescriptor"), "descriptorWithProcessIdentifier:", pid => i32);
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        let may = AEDeterminePermissionToAutomateTarget(msg!(*const c_void; to, "aeDesc"), event_class,
                                                        event_id, 0);
        // -600: macOS does not know the process yet, a moment after its start
        if may != NO_SUCH_PROCESS || Instant::now() >= deadline {
            return may == 0;
        }
        sleep(0.02);
    }
}

/// Hand files to one running app, by its process id: the Apple event "open
/// these documents", which is what macOS itself sends an app for a file.
/// NSWorkspace cannot do it: it picks the copy of the app itself, and that
/// can be a copy you run. Call it only after `may_hand_files` said yes:
/// then no question is put to you.
unsafe fn open_in(pid: i32, files: &[PathBuf]) -> Res<()> {
    let descriptor = class("NSAppleEventDescriptor");
    let to = msg!(Id; descriptor, "descriptorWithProcessIdentifier:", pid => i32);
    let event = msg!(Id; descriptor, "appleEventWithEventClass:eventID:targetDescriptor:returnID:transactionID:",
                     CORE_EVENT => u32, OPEN_DOCUMENTS => u32, to => Id, -1 => i16, 0 => i32);
    let list = msg!(Id; descriptor, "listDescriptor");
    for file in files {
        let text = Cf(cf_string(&file.to_string_lossy()));
        let url = msg!(Id; class("NSURL"), "fileURLWithPath:", text.0 => Id);
        let one = msg!(Id; descriptor, "descriptorWithFileURL:", url => Id);
        msg!((); list, "insertDescriptor:atIndex:", one => Id, 0 => isize); // index 0 adds at the end of the list
    }
    msg!((); event, "setParamDescriptor:forKeyword:", list => Id, DIRECT_OBJECT => u32);
    let mut error: Id = null_mut();
    msg!(Id; event, "sendEventWithOptions:timeout:error:", SEND_AND_GO_ON => usize, 5.0 => f64, &mut error => *mut Id);
    if !error.is_null() {
        return Err(format!("it did not take the files: {}", rust_string(msg!(Id; error, "localizedDescription"))));
    }
    Ok(())
}

/// Hand links to one running app, by its process id: the Apple event "open
/// this link", one for each. It is what macOS itself sends a browser for a
/// link. Call it only after `may_hand` said yes.
unsafe fn open_links_in(pid: i32, links: &[String]) -> Res<()> {
    let descriptor = class("NSAppleEventDescriptor");
    for link in links {
        let to = msg!(Id; descriptor, "descriptorWithProcessIdentifier:", pid => i32);
        let event = msg!(Id; descriptor, "appleEventWithEventClass:eventID:targetDescriptor:returnID:transactionID:",
                         GET_LINK => u32, GET_LINK => u32, to => Id, -1 => i16, 0 => i32);
        let text = Cf(cf_string(link));
        let one = msg!(Id; descriptor, "descriptorWithString:", text.0 => Id);
        msg!((); event, "setParamDescriptor:forKeyword:", one => Id, DIRECT_OBJECT => u32);
        let mut error: Id = null_mut();
        msg!(Id; event, "sendEventWithOptions:timeout:error:", SEND_AND_GO_ON => usize, 5.0 => f64, &mut error => *mut Id);
        if !error.is_null() {
            return Err(format!("it did not take the link: {}", rust_string(msg!(Id; error, "localizedDescription"))));
        }
    }
    Ok(())
}

/// The program file of an app: the one its Info.plist names, in Contents/MacOS.
unsafe fn program_of(app: &Path) -> Res<PathBuf> {
    let text = Cf(cf_string(&app.to_string_lossy()));
    let bundle = msg!(Id; class("NSBundle"), "bundleWithPath:", text.0 => Id);
    let program = if bundle.is_null() { null_mut() } else { msg!(Id; bundle, "executablePath") };
    if program.is_null() {
        return Err(format!("{} has no program file", app.display()));
    }
    Ok(PathBuf::from(rust_string(program)))
}

/// Hand files and links to an app that runs on the Agent screen already.
/// True when it took them. A browser of the Chromium family takes them as
/// the words of a second start on its own profile folder: such a browser
/// keeps to one copy a folder, so that start hands them to the copy that
/// runs, and ends. Any other app takes them as Apple events, where macOS
/// allows that for the app this runs in (see `may_hand_files`): false where
/// it does not, and nothing was sent.
unsafe fn hand(pid: i32, app: &Path, name: &str, files: &[PathBuf], links: &[String]) -> Res<bool> {
    if files.is_empty() && links.is_empty() {
        return Ok(true);
    }
    expect_window();
    if is_chromium(app) {
        let mut second = Command::new(program_of(app)?);
        second.args(start_words(app)?).args(files).args(links).process_group(0)
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let mut child = second.spawn().map_err(|e| format!("{name} did not take them: {e}"))?;
        tell_guard(child.id() as i32); // it ends by itself: this is for the start that does not
        // A start that does not hand them over (the copy that runs is just ending) stays
        // and is a browser itself. Its group is watched like a command's: its window is
        // taken on and moved onto the Agent screen (`adopt`).
        GROUPS.lock().unwrap().live.push(child.id() as i32);
        thread::spawn(move || {
            let _ = child.wait();
        });
        return Ok(true);
    }
    if !may_hand(pid, files, links) {
        return Ok(false);
    }
    if !files.is_empty() {
        open_in(pid, files)?;
    }
    open_links_in(pid, links)?;
    Ok(true)
}

/// Put an app's window on top of the other windows of the Agent screen: its
/// main one, else its first. Asked of the window through Accessibility: the
/// app is not made the front app, and your app keeps the keyboard.
unsafe fn raise(pid: i32) {
    let app = ax_app(pid);
    let window = ax_get(app.0, "AXMainWindow").or_else(|| app_windows(pid).into_iter().next());
    if let Some(window) = window {
        let action = Cf(cf_string("AXRaise"));
        AXUIElementPerformAction(window.0, action.0);
    }
}

/// Show a hidden app: its windows come on show where they are. The app does
/// not come in front and your front app keeps the keyboard (seen). What
/// `unhide` gives back says nothing: it was false for an app that came out.
unsafe fn show_app(pid: i32) {
    let app = msg!(Id; class("NSRunningApplication"), "runningApplicationWithProcessIdentifier:", pid => i32);
    if !app.is_null() {
        msg!(bool; app, "unhide");
    }
}

/// Hide an app again, as it was when it started: for one that came in front
/// of your apps before its windows are on the display. Seen with Brave, which
/// comes in front by itself when it starts.
unsafe fn hide_app(pid: i32) {
    let app = msg!(Id; class("NSRunningApplication"), "runningApplicationWithProcessIdentifier:", pid => i32);
    if !app.is_null() {
        msg!(bool; app, "hide");
    }
}

/// The windows an app has, as Accessibility lists them: its documents, its
/// panels and its dialogs, also while the app is hidden.
unsafe fn app_windows(pid: i32) -> Vec<Cf> {
    let app = ax_app(pid);
    ax_list(app.0, "AXWindows").into_iter().filter(|window| ax_frame(window.0).is_some()).collect()
}

/// Whether a place is, in whole or in part, on a display other than the
/// second one: on a screen of yours.
unsafe fn on_your_screens(frame: &Rect, display: u32) -> bool {
    displays().iter().any(|&other| other != display && overlap(frame, &CGDisplayBounds(other)))
}

/// Whether an app has a real window on show on a screen of yours. It never
/// should, so it is remembered for the report.
unsafe fn shows_on_your_screen(app: &App, display: u32, windows: &[Window]) -> bool {
    let shows = windows.iter().any(|w| w.pid == app.process.pid && real(w) && on_your_screens(&w.frame, display));
    if shows {
        saw(format!("a window of {} was on show on your screen", app.name));
    }
    shows
}

/// A place on the display for a window of a size: on one row under the menu
/// bar, right of what is there. With no room left there, stepped down from
/// the top left.
fn free_place(display: &Rect, size: Size, taken: &[Rect]) -> Point {
    let top = display.origin.y + MENU_BAR + 14.0;
    let rights = taken.iter().map(|other| other.origin.x + other.size.width);
    let left = rights.fold(display.origin.x + 20.0, f64::max) + 10.0;
    if left + size.width <= display.origin.x + display.size.width - 10.0 {
        return Point { x: left, y: top };
    }
    let step = 30.0 * (taken.len() % 8) as f64;
    Point { x: display.origin.x + 30.0 + step, y: top + step }
}

/// Move windows of one app onto the display, through Accessibility, each to
/// a free place beside the windows of the started apps that are on it.
unsafe fn place(display: u32, windows: &[Cf]) {
    let bounds = CGDisplayBounds(display);
    let ours: Vec<i32> = started_apps().iter().map(|app| app.process.pid).collect();
    let mut taken: Vec<Rect> = windows_on_screen().iter()
        .filter(|w| w.layer == 0 && ours.contains(&w.pid) && real(w) && overlap(&w.frame, &bounds)
            && !on_your_screens(&w.frame, display))
        .map(|w| w.frame).collect();
    for window in windows {
        let Some(frame) = ax_frame(window.0) else { continue };
        let at = free_place(&bounds, frame.size, &taken);
        let value = Cf(AXValueCreate(AX_POINT, &at as *const Point as *const c_void));
        ax_set(window.0, "AXPosition", value.0);
        taken.push(Rect { origin: at, size: frame.size });
    }
}

/// Start a NEW copy of an app straight onto the Agent screen, with files
/// to open or none. The app is given by its name or by the path of its .app.
/// Gives its process id.
///
/// macOS cannot be told which display a new app opens on. So the app starts
/// hidden, its windows are moved onto the display through Accessibility
/// while they are hidden, and only then it is shown. The files are handed to
/// it after that, and come up as tabs of the window it has. Seen with
/// Calculator, TextEdit, Font Book and Dictionary: no window is on show on
/// your screen at any moment, and the app is never the front app.
///
/// Where that cannot be done, a window of the app is on show on your screen
/// for a moment until it is moved (seen with Preview and a picture: 0.04
/// to 0.08 seconds):
///   - the app may not be handed files (see `may_hand_files`). The files
///     then go to the start itself, and the app shows itself for them.
///   - the app makes no window by itself (a viewer). It shows itself when
///     it gets its files.
///
/// An app that makes no window in WINDOW_WAIT seconds stays hidden and keeps
/// running: the keeper brings it out when it has a window. An app with
/// several windows has them all moved: the wait ends when no new window has
/// come for a moment.
unsafe fn start(display: u32, app: &str, files: &[&str]) -> Res<i32> {
    let files: Vec<String> = files.iter().map(|file| file.to_string()).collect();
    start_at(display, &app_path(app)?, &files, &[], &[], false)
}

/// `start`, for an app given by its folder, and what the order `open` adds
/// to it: links to open, more words for the app's start, and `again`: an app
/// that runs on the Agent screen already gets no second copy. That copy
/// takes the files and the links (`hand`), and its window comes on top of
/// the others there. Where it cannot take them, a new copy is started with
/// them after all.
unsafe fn start_at(display: u32, path: &Path, files: &[String], links: &[String], more: &[String],
                   again: bool) -> Res<i32> {
    let name = path.file_stem().map(|name| name.to_string_lossy().into_owned())
        .unwrap_or(path.to_string_lossy().into_owned());
    let path = path.to_path_buf();
    // A word that starts with - is no link: a browser would read it as one of its settings.
    if let Some(link) = links.iter().find(|link| link.starts_with('-')) {
        return Err(format!("{} is no link", quote(link)));
    }
    // An app built on Chromium runs on a profile folder, one copy per folder: a new copy
    // on the folder of the copy you use would hand its start to that copy, which opens a
    // window on your screen. A browser of that family (Brave, Chrome, Edge) is given a
    // folder of its own on its command line, see `start_words`. An Electron app (Cursor)
    // or a web app made by a browser is refused, before anything is launched: none was
    // ever started, and it is not known that one keeps to a folder given that way.
    if is_chromium(&path) {
        if !is_browser(&path) {
            return Err(format!("{name} was not started: it is built on Chromium and is not a browser (an \
                                Electron app, or a web app made by a browser). A new copy of such an app would \
                                run on the profile of the copy you use, or hand its start to that copy, which \
                                opens a window on your screen. Only the browsers of that family are started \
                                here (Brave, Chrome, Edge): each on a profile folder of its own."));
        }
        // The profile folder is this program's to give (`start_words`). One given with the
        // start comes after it and would win: on the folder of the copy you use, the start
        // is handed to that copy.
        if more.iter().any(|word| word.trim_start_matches('-').starts_with("user-data-dir")) {
            return Err(format!("{name} was not started: on the Agent screen a browser runs on a profile folder \
                                of its own, and --user-data-dir would put it on another. Leave that word out."));
        }
    }
    let mut opened = Vec::new();
    for file in files {
        opened.push(Path::new(file).canonicalize().map_err(|_| format!("there is no file {}", quote(file)))?);
    }
    // A browser of that family is one copy per profile folder: a second start would hand
    // itself to the copy that runs here already and end. That copy is the answer. So it
    // is for any app when `again` is set.
    if is_chromium(&path) || again {
        if let Some(runs) = started_apps().iter().rev().find(|app| app.name == name && alive(&app.process)) {
            let pid = runs.process.pid;
            if hand(pid, &path, &name, &opened, links)? {
                eprintln!("{name} runs on the Agent screen already (process {pid}): no second copy");
                if again {
                    raise(pid);
                }
                return Ok(pid);
            }
        }
    }
    if AXIsProcessTrusted() == 0 {
        return Err(format!("{name} was not started: its windows are moved onto the Agent screen through \
                            Accessibility, and that is not allowed for the app this runs in \
                            (System Settings > Privacy & Security > Accessibility)"));
    }
    start_guard()?;
    let pool = objc_autoreleasePoolPush();
    let started = start_hidden(display, &path, &name, &opened, links, more);
    objc_autoreleasePoolPop(pool);
    started
}

/// The work of `start`, with the app's folder and the files checked.
unsafe fn start_hidden(display: u32, path: &Path, name: &str, files: &[PathBuf], links: &[String],
                       more: &[String]) -> Res<i32> {
    // A browser of the Chromium family takes its files and links as words of its
    // start, after its own: it opens each as a page. It needs no Apple event for them.
    let mut words = more.to_vec();
    let (files, links): (&[PathBuf], &[String]) = if is_chromium(path) {
        words.extend(files.iter().map(|file| file.to_string_lossy().into_owned()));
        words.extend(links.iter().cloned());
        (&[], &[])
    } else {
        (files, links)
    };
    let given = !files.is_empty() || !links.is_empty();
    let mut process = launch_new(path, &[], &[], &words, name)?;
    // The files and links are handed over when the app is on the display. Where that
    // is not allowed, this copy is ended and one is started with them.
    let hand_over = given && may_hand(process.pid, files, links);
    if given && !hand_over {
        end_processes(&[process]);
        process = launch_new(path, files, links, &words, name)?;
    }
    let pid = process.pid;
    APPS.lock().unwrap().push(App { process, name: name.to_string(), stage: Stage::Starting, back: None, again: 0 });

    // Its own first windows: moved while it is hidden, then it is shown.
    let (element, deadline) = (ax_app(pid), Instant::now() + Duration::from_secs_f64(WINDOW_WAIT));
    let (mut count, mut since, mut answers) = (0, Instant::now(), None);
    let mut stage = Stage::Hidden;
    while Instant::now() < deadline {
        if !alive(&process) {
            return Err(format!("{name} ended right after it started"));
        }
        // A browser comes in front of your apps by itself when it shows its first
        // window, though it was started hidden (seen with Brave). The watcher gives your
        // app the front back and hides this one again (see `look`). It looks every
        // 10 ms for as long as the start lasts, so that this is as short as it can be.
        expect_window();
        if answers.is_none() && ax_text(element.0, "AXRole").is_some() {
            answers = Some(Instant::now()); // it answers Accessibility: it has done starting
        }
        let windows = app_windows(pid);
        if windows.len() != count {
            (count, since) = (windows.len(), Instant::now());
        }
        // All its windows are there when no new one has come for a moment.
        // An app that got files with its start is not hidden any more: its
        // window is moved the moment it is there.
        if count > 0 && (since.elapsed().as_secs_f64() >= 0.15 || given && !hand_over) {
            if let Some(app) = started_apps().iter().rev().find(|app| app.process.pid == pid) {
                shows_on_your_screen(app, display, &windows_on_screen());
            }
            place(display, &windows);
            // Not shown while it has the front: it would be on show in front of your apps.
            let patience = Instant::now() + Duration::from_secs(1);
            while front_process() == Some(pid) && Instant::now() < patience {
                hide_app(pid);
                sleep(0.02);
            }
            show_app(pid);
            stage = Stage::Shown;
            break;
        }
        // With files to hand over there is no long wait for a window the app
        // may never make by itself.
        if count == 0 && hand_over && answers.is_some_and(|at: Instant| at.elapsed().as_secs_f64() >= 0.5) {
            break;
        }
        sleep(if hand_over || !given { 0.02 } else { 0.005 });
    }
    set_stage(pid, stage);

    if given {
        if hand_over && stage == Stage::Shown {
            // The files go to it once its window is on show. A document that
            // comes sooner cannot be a tab of that window: it came up as a
            // window of its own, on your screen (seen, 2 starts in 3).
            let (bounds, patience) = (CGDisplayBounds(display), Instant::now() + Duration::from_secs(2));
            while !windows_on_screen().iter().any(|w| w.pid == pid && real(w) && overlap(&w.frame, &bounds)) {
                if Instant::now() >= patience {
                    break;
                }
                sleep(0.01);
            }
            sleep(0.05);
        }
        let before: Vec<u32> = windows_on_screen().iter().filter(|w| w.pid == pid).map(|w| w.id).collect();
        if hand_over {
            let handed = if files.is_empty() { Ok(()) } else { open_in(pid, files) };
            if let Err(why) = handed.and_then(|_| open_links_in(pid, links)) {
                end_processes(&[process]);
                return Err(format!("{name} was ended again: {why}"));
            }
        }
        // The keeper at full speed until the documents are on show: it moves
        // a window that comes up on your screen at once.
        let (sent, mut came) = (Instant::now(), None);
        while sent.elapsed().as_secs_f64() < 5.0 && !came.is_some_and(|at: Instant| at.elapsed().as_secs_f64() >= 0.3) {
            let windows = windows_on_screen();
            keep(display, &windows);
            let new_one = windows.iter().any(|w| w.pid == pid && real(w) && !before.contains(&w.id));
            if came.is_none() && (!hand_over || new_one) {
                came = Some(Instant::now());
            }
            sleep(0.01);
        }
        stage = started_apps().iter().rev().find(|app| app.process.pid == pid).map_or(stage, |app| app.stage);
    }
    if stage == Stage::Hidden {
        let locked = " (your screen is locked, and Accessibility gives nothing back while it is)";
        let why = if screen_locked() { locked } else { "" };
        eprintln!("{name} (process {pid}) has made no window{why}: it stays hidden until it has one");
    }
    Ok(pid)
}

/// What the order `open` asks for, see `serve`.
#[derive(Default)]
struct Wanted {
    /// The app: its name or the path of its .app.
    app: Option<String>,
    /// The app, by its bundle id.
    bundle: Option<String>,
    /// The app that edits plain text.
    text: bool,
    files: Vec<String>,
    links: Vec<String>,
    /// More words for the app's start.
    words: Vec<String>,
    /// A new copy, also when one runs on the Agent screen already.
    new_copy: bool,
}

/// Finder: one copy for the whole Mac, and it is yours.
const FINDER: &str = "/System/Library/CoreServices/Finder.app";

/// The text of one field of the order `open`: two hex digits a byte.
fn unhex(field: &str) -> Option<String> {
    if field.len() % 2 != 0 {
        return None;
    }
    let bytes: Option<Vec<u8>> =
        (0..field.len()).step_by(2).map(|at| u8::from_str_radix(field.get(at..at + 2)?, 16).ok()).collect();
    String::from_utf8(bytes?).ok()
}

/// The fields of the order `open`, read.
fn wanted_of(fields: &str) -> Res<Wanted> {
    let mut wanted = Wanted::default();
    for field in fields.split_whitespace() {
        let no_field = || format!("{} is no field of the order open", quote(field));
        let (kind, value) = field.split_once('=').ok_or_else(no_field)?;
        let text = || unhex(value).ok_or(format!("the field {} of the order open is not text written in hex", quote(field)));
        match kind {
            "a" => wanted.app = Some(text()?),
            "b" => wanted.bundle = Some(text()?),
            "f" => wanted.files.push(text()?),
            "u" => wanted.links.push(text()?),
            "w" => wanted.words.push(text()?),
            "n" => wanted.new_copy = value == "1",
            "t" => wanted.text = value == "1",
            _ => return Err(no_field()),
        }
    }
    Ok(wanted)
}

/// The app macOS opens a file with, or a link when there is no file: its folder.
unsafe fn default_app(file: Option<&String>, link: Option<&String>) -> Res<PathBuf> {
    let (url, what) = match (file, link) {
        (Some(file), _) => {
            let text = Cf(cf_string(file));
            (msg!(Id; class("NSURL"), "fileURLWithPath:", text.0 => Id), file)
        }
        (None, Some(link)) => {
            let text = Cf(cf_string(link));
            (msg!(Id; class("NSURL"), "URLWithString:", text.0 => Id), link)
        }
        (None, None) => return Err("open was given no app, no file and no link".to_string()),
    };
    if url.is_null() {
        return Err(format!("{} is no link", quote(what)));
    }
    let app = msg!(Id; msg!(Id; class("NSWorkspace"), "sharedWorkspace"), "URLForApplicationToOpenURL:", url => Id);
    if app.is_null() {
        return Err(format!("no app is set to open {}", quote(what)));
    }
    Ok(PathBuf::from(rust_string(msg!(Id; app, "path"))))
}

/// The app with a bundle id (com.apple.TextEdit): its folder.
unsafe fn app_of_bundle(id: &str) -> Res<PathBuf> {
    let text = Cf(cf_string(id));
    let app = msg!(Id; msg!(Id; class("NSWorkspace"), "sharedWorkspace"), "URLForApplicationWithBundleIdentifier:",
                   text.0 => Id);
    if app.is_null() {
        return Err(format!("there is no app with the bundle id {}", quote(id)));
    }
    Ok(PathBuf::from(rust_string(msg!(Id; app, "path"))))
}

/// The app that edits plain text on this Mac: its folder. TextEdit where
/// macOS does not say (the call is an old one Apple wants replaced).
unsafe fn text_editor() -> PathBuf {
    /// CFURLRef LSCopyDefaultApplicationURLForContentType(CFStringRef, LSRolesMask, CFErrorRef *)
    type DefaultFor = unsafe extern "C" fn(Id, u32, *mut Id) -> Id;
    const EDITOR: u32 = 4; // kLSRolesEditor
    let ask = dlsym(RTLD_DEFAULT, c"LSCopyDefaultApplicationURLForContentType".as_ptr());
    if !ask.is_null() {
        let kind = Cf(cf_string("public.plain-text"));
        let app = Cf(std::mem::transmute::<*mut c_void, DefaultFor>(ask)(kind.0, EDITOR, null_mut()));
        if !app.0.is_null() {
            return PathBuf::from(rust_string(msg!(Id; app.0, "path")));
        }
    }
    PathBuf::from("/System/Applications/TextEdit.app")
}

/// The order `open`: files and links opened with an app on the Agent screen.
/// The app is the one named, else the one macOS opens the first file or link
/// with. One that runs on the Agent screen already takes them, and gets no
/// second copy unless a new copy is asked for. Gives the app's process id
/// and its name.
unsafe fn open_wanted(display: u32, wanted: &Wanted) -> Res<(i32, String)> {
    let pool = objc_autoreleasePoolPush();
    let done = (|| {
        let path = match (&wanted.app, &wanted.bundle) {
            (Some(app), _) => app_path(app)?,
            (None, Some(id)) => app_of_bundle(id)?,
            (None, None) if wanted.text => text_editor(),
            (None, None) => default_app(wanted.files.first(), wanted.links.first())?,
        };
        let name = path.file_stem().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        if path == Path::new(FINDER) || name == "Finder" {
            return Err("Finder has one copy on a Mac, and it is on your own screen: nothing of it can be \
                        shown on the Agent screen".to_string());
        }
        let pid = start_at(display, &path, &wanted.files, &wanted.links, &wanted.words, !wanted.new_copy)?;
        Ok((pid, name))
    })();
    objc_autoreleasePoolPop(pool);
    done
}

/// The program file a process runs, as the kernel knows it. None when there
/// is no such process, or it is not this user's.
unsafe fn program_file(pid: i32) -> Option<PathBuf> {
    let mut path = [0u8; 4096]; // PROC_PIDPATHINFO_MAXSIZE
    let length = proc_pidpath(pid, path.as_mut_ptr() as *mut c_void, path.len() as u32);
    (length > 0).then(|| PathBuf::from(String::from_utf8_lossy(&path[..length as usize]).into_owned()))
}

/// The order `copies`: the copies of an app of the agent that run and are
/// not the agent's, so yours. They run the same program file, and are
/// neither an app this program started nor a process one of those started.
/// A script that names the app cannot say which copy it means, so the shell
/// tool runs none for it while there is such a copy.
unsafe fn other_copies(pid: i32) -> Res<Vec<i32>> {
    let apps: Vec<i32> = started_apps().iter().filter(|app| alive(&app.process)).map(|app| app.process.pid).collect();
    if !apps.contains(&pid) {
        return Err(format!("process {pid} is no app on the Agent screen"));
    }
    let Some(program) = program_file(pid) else { return Err(format!("process {pid} has ended")) };
    let own = descendants(&apps);
    Ok(all_processes().into_iter()
        .filter(|other| !apps.contains(other) && !own.contains(other) && program_file(*other).as_ref() == Some(&program))
        .collect())
}

/// The commands of the agent's shell, as this program knows them: each runs
/// in a process group of its own (the shell tool's sandbox starts it so), and
/// the shell tool writes the group's number as the command's first step, one
/// a line, to a file it names with the order `groups`.
struct Groups {
    /// The file, once it was named.
    file: Option<PathBuf>,
    /// How far it was read.
    read: u64,
    /// The groups that still have a process.
    live: Vec<i32>,
}

static GROUPS: Mutex<Groups> = Mutex::new(Groups { file: None, read: 0, live: Vec::new() });

/// One round of reading the groups: what was written to the file since the
/// last round is taken in, and a group with no process left is forgotten
/// (macOS gives its number to a later one, which may be yours). True when a
/// new group came: a command has just started.
fn read_groups() -> bool {
    let mut groups = GROUPS.lock().unwrap();
    let mut new = false;
    if let Some(size) = groups.file.as_ref().and_then(|file| std::fs::metadata(file).ok()).map(|about| about.len()) {
        if size < groups.read {
            groups.read = 0; // the file was written anew
        }
        let mut bytes = Vec::new();
        let opened = groups.file.as_ref().filter(|_| size > groups.read).and_then(|file| std::fs::File::open(file).ok());
        if let Some(mut opened) = opened {
            if opened.seek(SeekFrom::Start(groups.read)).is_ok() && opened.read_to_end(&mut bytes).is_ok() {
                // whole lines only: one that is still being written is read in the next round
                let whole = bytes.iter().rposition(|&byte| byte == b'\n').map_or(0, |end| end + 1);
                for line in String::from_utf8_lossy(&bytes[..whole]).lines() {
                    match line.trim().parse::<i32>() {
                        Ok(group) if group > 1 && !groups.live.contains(&group) => {
                            groups.live.push(group);
                            new = true;
                        }
                        _ => {}
                    }
                }
                groups.read += whole as u64;
            }
        }
    }
    groups.live.retain(|&group| {
        unsafe { killpg(group, 0) == 0 || std::io::Error::last_os_error().raw_os_error() != Some(NO_SUCH_GROUP) }
    });
    new
}

/// Whether a process belongs to a command of the agent's shell: it, or one
/// of the processes it descends from, is in one of the commands' groups. A
/// program keeps the group of the command that started it, also when the
/// command itself has ended (seen, with a program that cut itself loose from
/// its parent). One that takes a group of its own is still found through its
/// parent, for as long as that runs.
unsafe fn of_a_command(pid: i32, groups: &[i32]) -> bool {
    let (mut pid, mut steps) = (pid, 0);
    while pid > 1 && steps < 32 {
        let Some(info) = process_info(pid) else { return false };
        if groups.contains(&(info.group as i32)) {
            return true;
        }
        (pid, steps) = (info.parent as i32, steps + 1);
    }
    false
}

/// The app that had macOS open this one, as macOS keeps it. None when nobody
/// did, or this macOS does not say.
unsafe fn opener(pid: i32) -> Option<i32> {
    let serial_of = std::mem::transmute::<*mut c_void, SerialOfPid>(private_function("GetProcessForPID")?);
    let ask = std::mem::transmute::<*mut c_void, AboutProcess>(private_function("ProcessInformationCopyDictionary")?);
    let mut serial = Serial::default();
    if serial_of(pid, &mut serial) != 0 {
        return None;
    }
    let (about, key) = (Cf(ask(&serial, u32::MAX)), Cf(cf_string("ParentPSN")));
    let by = if about.0.is_null() { 0 } else { number_in(about.0, key.0) }; // both halves of its serial in one number
    if by == 0 { None } else { pid_of(&Serial { high: (by >> 32) as u32, low: by as u32 }) }
}

/// Whether a program is there because one of these apps started it: the app
/// runs it itself (one of its parents is the app), or had macOS open it
/// (`opener`). The helpers macOS runs for an app are neither (seen with the
/// one that draws its Save window): they draw inside the app's own window
/// and go where it goes.
///
/// Not a browser macOS opened for a link, nor another app built on Chromium:
/// it runs on your own profile, with your logins, so it is yours (`start_at`
/// starts none that way either).
unsafe fn of_an_app(pid: i32, apps: &[i32]) -> bool {
    let (mut up, mut steps) = (pid, 0);
    while up > 1 && steps < 32 {
        if apps.contains(&up) {
            return true;
        }
        let Some(info) = process_info(up) else { break };
        (up, steps) = (info.parent as i32, steps + 1);
    }
    opener(pid).is_some_and(|by| apps.contains(&by))
        && !program_file(pid).is_some_and(|program| program.ancestors().any(|folder| is_chromium(folder)))
}

/// Whether a program has only just started. macOS knows who had it opened a
/// moment after its start (seen: 0.006 to 0.03 seconds): a look before that
/// says nobody did.
fn just_started(program: &Process) -> bool {
    let (now, born) = (clock(), program.born);
    now.0 as f64 - born.0 as f64 + (now.1 as f64 - born.1 as f64) / 1e6 < JUST_STARTED
}

/// Who of the agent started a program: a command of its shell, or one of
/// `apps`. None for any other program, and for one it is too soon to know of
/// (`just_started`): that one is asked about again.
unsafe fn started_by(pid: i32, groups: &[i32], apps: &[i32]) -> Option<&'static str> {
    /// The programs no app of the agent started: that does not change, and they are not asked about again.
    static NOT_THEIRS: Mutex<Vec<Process>> = Mutex::new(Vec::new());
    if of_a_command(pid, groups) {
        return Some("a command of the agent's shell");
    }
    let program = process(pid)?;
    let mut others = NOT_THEIRS.lock().unwrap();
    if others.contains(&program) {
        return None;
    }
    if of_an_app(pid, apps) {
        return Some("an app of the agent");
    }
    if !just_started(&program) {
        others.retain(|other| alive(other));
        others.push(program);
    }
    None
}

/// What a command of the agent's shell starts by itself is the agent's too:
/// a program run by its path, a window a script makes (Python, Swift). macOS
/// opens such a window where it opens any new one, on your screen as a rule,
/// and nothing tells it otherwise: a process has no screen of its own on a
/// Mac. So each round the windows on show are looked through for one of a
/// process of such a command. That process is taken on as an app of the
/// agent, like one this program started: it is hidden at once, the keeper
/// moves its windows onto the Agent screen and shows it there (`keep`, an
/// app that is hidden and has a window), the guard ends it with this program,
/// and the scan reads it. Until the round that finds it, its window is on
/// show where macOS put it: up to WATCH_EVERY seconds, and 10 ms in the first
/// second of a command. A program that makes itself the front app, as most
/// do when they start, has your keyboard for that time.
///
/// The same for a program an app of the agent starts (`of_an_app`): the
/// agent opens a picture in its browser's list of downloads, and Preview comes
/// up (seen: 0.04 seconds on your screen). Not when the app is with you
/// (`send_away`): then you opened it.
///
/// While your screen shows an app of yours in full screen, such a window comes
/// up on the desktop behind it, on show nowhere. So the new windows are looked
/// at too (`new_windows`), as soon as they are on a desktop.
///
/// Not taken on: an app a command asks macOS itself to start (it is no
/// process of the command; the run's own `open` is the way for that), and an
/// app of yours that ran already when a command or an app of the agent
/// handed it something: it is your copy, and it opens that on your screen.
unsafe fn adopt(windows: &[Window]) {
    /// New windows that may be of a program the agent started: their ids, and since when. Each is looked at
    /// until it is on a desktop, for WINDOW_WAIT seconds.
    static WAITING: Mutex<Vec<(u32, Instant)>> = Mutex::new(Vec::new());
    let new = new_windows(); // in every round: it is what came since the last one
    let groups = GROUPS.lock().unwrap().live.clone();
    let apps: Vec<App> = started_apps().into_iter().filter(|app| alive(&app.process)).collect();
    if groups.is_empty() && apps.is_empty() {
        return;
    }
    let known: Vec<i32> = apps.iter().map(|app| app.process.pid).chain([std::process::id() as i32]).collect();
    let here: Vec<i32> = apps.iter().filter(|app| app.stage != Stage::WithYou).map(|app| app.process.pid).collect();
    let may_be = |pid: i32| !known.contains(&pid) && (started_by(pid, &groups, &here).is_some()
        || process(pid).is_some_and(|program| just_started(&program)));
    let (mut waiting, mut behind) = (WAITING.lock().unwrap(), Vec::new());
    waiting.extend(new.into_iter().map(|id| (id, Instant::now())));
    waiting.retain(|&(id, since)| {
        match window_of(id) {
            Some(window) if !may_be(window.pid) => return false,
            Some(window) if on_a_desktop(id) => behind.push(window),
            _ => {}
        }
        since.elapsed().as_secs_f64() < WINDOW_WAIT
    });
    let mut asked = known.clone();
    for window in windows.iter().chain(&behind).filter(|w| w.layer != MENU_BAR_SIGNS && real(w)) {
        let pid = window.pid;
        if asked.contains(&pid) {
            continue;
        }
        asked.push(pid);
        let Some(by) = started_by(pid, &groups, &here) else { continue };
        let Some(process) = process(pid) else { continue };
        match start_guard() {
            Ok(()) => tell_guard(pid),
            Err(e) => eprintln!("{e}"),
        }
        // Off your screen first. Not taken on while it still has the front: the keeper
        // would show it there, in front of your apps.
        hide_app(pid);
        let patience = Instant::now() + Duration::from_secs(1);
        while front_process() == Some(pid) && Instant::now() < patience {
            hide_app(pid);
            sleep(0.02);
        }
        let name = app_name(pid);
        eprintln!("{name} (process {pid}) was started by {by}: it is the agent's now, and its windows go to the Agent screen");
        APPS.lock().unwrap().push(App { process, name, stage: Stage::Hidden, back: None, again: 0 });
    }
}

/// One round of the keeper. A window a started app opens later has to be on
/// the Agent screen too. The app tells of it, and it is moved at once
/// (`listen`). This is for the windows nobody told of: any window on show of a
/// started app that lies on a screen of yours is moved onto the display.
/// Seen: such a window was on your screen for about 0.1 seconds, and for 0.01
/// to 0.06 after `expect_window`. And an app that is still hidden because it
/// had no window is brought out once it has one.
unsafe fn keep(display: u32, windows: &[Window]) {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _one = ONE_AT_A_TIME.lock().unwrap();
    for app in started_apps() {
        let pid = app.process.pid;
        if !alive(&app.process) {
            continue;
        }
        if app.stage == Stage::WithYou {
            follow_away(display, pid, windows);
            continue;
        }
        let astray = shows_on_your_screen(&app, display, windows);
        if app.stage == Stage::Hidden {
            let found = app_windows(pid);
            if !found.is_empty() {
                place(display, &found);
                show_app(pid);
                set_stage(pid, Stage::Shown);
            }
        } else if app.stage == Stage::Shown && astray {
            let astray: Vec<Cf> = app_windows(pid).into_iter()
                .filter(|window| ax_frame(window.0).is_some_and(|frame| on_your_screens(&frame, display))).collect();
            place(display, &astray);
        }
    }
}

// ---- the windows that come later
//
// The rule, for every app: a window of an app of the agent is on the Agent
// screen. A new document comes up there by itself, as a tab (see
// APP_SETTINGS). Any other new window comes up on your screen, wherever the
// app's other windows are (seen), and no app can be told otherwise. So each
// app of the agent is asked once to tell of every window it makes, whatever
// it is, and that window is moved the moment it is told of.
//
// It is also the only way to some of them. While your screen shows an app of
// yours in full screen, a new window comes up on the desktop behind it: you
// do not see it, and neither does the agent, as no list has it, not the one
// of the windows on show and not the app's own (seen with 10 of 22 kinds of
// windows). The app tells of it all the same, and it moves from there too.

/// An app that tells of its new windows (`listen`).
struct Listener {
    process: Process,
    /// The AXObserver: when it is released it takes itself off the run loop.
    _observer: Cf,
}

/// A new window an app told of.
struct NewWindow {
    window: Cf,
    pid: i32,
    since: Instant,
}

thread_local! {
    /// The windows told of in the last NEW_FOR seconds. Only the listening thread has them.
    static NEW_WINDOWS: RefCell<Vec<NewWindow>> = const { RefCell::new(Vec::new()) };
}

/// What macOS calls, on the listening thread, the moment an app made a window.
unsafe extern "C" fn window_came(_observer: Id, window: Id, _what: Id, _info: *mut c_void) {
    let mut pid = 0;
    if AXUIElementGetPid(window, &mut pid) == 0 {
        AXUIElementSetMessagingTimeout(window, 1.0);
        let window = Cf(CFRetain(window));
        NEW_WINDOWS.with_borrow_mut(|all| all.push(NewWindow { window, pid, since: Instant::now() }));
    }
}

/// One look at the windows told of: each that is on a screen of yours is moved
/// onto the Agent screen. An app may move a window once more after it told of
/// it, or put it back where it was, so each is looked after for NEW_FOR
/// seconds. True when one was moved now.
unsafe fn bring(display: u32) -> bool {
    let stage_of = |pid: i32| started_apps().into_iter().rev()
        .find(|app| app.process.pid == pid && alive(&app.process)).map(|app| app.stage);
    let (mut windows, mut moved) = (NEW_WINDOWS.take(), false);
    windows.retain_mut(|new| {
        match stage_of(new.pid) {
            None | Some(Stage::WithYou) => return false, // ended, or with you: then its windows are with you too
            Some(Stage::Starting | Stage::Hidden) => {
                new.since = Instant::now(); // `start` and the keeper move its first windows, and it is looked at after that
                return true;
            }
            Some(Stage::Shown | Stage::Returning) => {}
        }
        if ax_frame(new.window.0).is_some_and(|frame| on_your_screens(&frame, display)) {
            // Not while an app changes screens (`send_away`). The place was asked for before that: an app
            // that is slow to answer must not hold the watcher up.
            let _round = ROUND.lock().unwrap_or_else(|broken| broken.into_inner());
            if stage_of(new.pid) != Some(Stage::WithYou) {
                place(display, std::slice::from_ref(&new.window));
                moved = true;
            }
        }
        new.since.elapsed().as_secs_f64() < NEW_FOR
    });
    NEW_WINDOWS.with_borrow_mut(|all| all.append(&mut windows));
    moved
}

/// Have every app of the agent tell of its new windows, and move them: a
/// thread of its own, for as long as this program runs. An app is asked as
/// soon as it answers, also while it starts. It can be slow to answer then,
/// so this is no work for the watcher, which must not wait. Between two
/// windows this thread sleeps: it asks no app anything.
fn listen(display: u32) {
    thread::spawn(move || unsafe {
        let mut listeners: Vec<Listener> = Vec::new();
        loop {
            let pool = objc_autoreleasePoolPush();
            listeners.retain(|one| alive(&one.process));
            for app in started_apps() {
                if listeners.iter().any(|one| one.process == app.process) || !alive(&app.process) {
                    continue;
                }
                let mut observer: Id = null_mut();
                if AXObserverCreate(app.process.pid, window_came, &mut observer) != 0 {
                    continue;
                }
                let (observer, element, what) = (Cf(observer), ax_app(app.process.pid), Cf(cf_string("AXWindowCreated")));
                // One that does not answer yet is asked again in the next round.
                if AXObserverAddNotification(observer.0, element.0, what.0, null_mut()) == 0 {
                    CFRunLoopAddSource(CFRunLoopGetCurrent(), AXObserverGetRunLoopSource(observer.0), RUN_LOOP_DEFAULT_MODE);
                    listeners.push(Listener { process: app.process, _observer: observer });
                }
            }
            let wait = if bring(display) { MOVED_LOOK } else { WATCH_EVERY };
            // The windows come in here (`window_came`), and each ends the wait.
            match CFRunLoopRunInMode(RUN_LOOP_DEFAULT_MODE, wait, 1) {
                RUN_LOOP_FINISHED => sleep(wait), // no app yet
                RUN_LOOP_HANDLED => {
                    // Some apps come in front of yours with a new window (a browser): not until the watcher's next round.
                    let _round = ROUND.lock().unwrap_or_else(|broken| broken.into_inner());
                    look();
                }
                _ => {}
            }
            objc_autoreleasePoolPop(pool);
        }
    });
}

/// How many rounds a window of yours that will not move is tried before it is left alone.
const HOME_TRIES: u32 = 5;

/// Windows of yours that were found on the Agent screen and would not move: window id, rounds tried.
static STRAYS: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());

/// Apps of yours lent to the agent: the agent's app_exchange take
/// (AutoCua/mac/controller/view.py) put a window of theirs on the Agent
/// screen. Their windows there stay there (`send_home` leaves them)
/// until a later `lend` finds none of theirs there or `give_back` ends the
/// loan. Never in APPS: an app in APPS is sent back when it comes in front of
/// your apps and ended with the Agent screen.
static LENT: Mutex<Vec<Process>> = Mutex::new(Vec::new());

/// While a command you allowed runs, from `hold` until `lend`: `send_home`
/// waits, so what the command puts on the Agent screen is not sent back
/// before `lend` has seen it. When it came, and the windows on show then.
static HOLD: Mutex<Option<(Instant, Vec<Window>)>> = Mutex::new(None);

/// The longest `send_home` waits for `lend`: a command that never ends, or an
/// agent that is gone, does not leave your windows on the Agent screen.
const HOLD_LIMIT: Duration = Duration::from_secs(150);

/// Where a lent window was on your screen before the command put it on the
/// Agent screen, by its window id: `send_home` puts it back there.
static HOMES: Mutex<Vec<(u32, Rect)>> = Mutex::new(Vec::new());

/// The lent apps that still run, by process id.
unsafe fn lent_now() -> Vec<i32> {
    LENT.lock().unwrap().iter().filter(|process| alive(process)).map(|process| process.pid).collect()
}

/// The order `lend`, after a command you allowed: the apps of yours with a
/// window on the Agent screen now are the lent ones, in place of those lent
/// before, and the hold ends. A window of theirs that was on a screen of yours
/// when `hold` came has that place kept (HOMES). Gives their process ids.
unsafe fn lend(display: u32) -> Vec<i32> {
    let windows = windows_on_screen();
    let bounds = CGDisplayBounds(display);
    let middle_on = |frame: &Rect| holds(&bounds, frame.origin.x + frame.size.width / 2.0, frame.origin.y + frame.size.height / 2.0);
    let ours: Vec<i32> = started_apps().iter().map(|app| app.process.pid).collect();
    let me = std::process::id() as i32;
    // yours as `send_home` takes them: ordinary windows on the Agent screen of no app the agent started
    let mut there: Vec<Window> = windows.iter().copied()
        .filter(|w| w.layer == 0 && real(w) && !ours.contains(&w.pid) && w.pid != me && middle_on(&w.frame)).collect();
    if !there.is_empty() {
        let theirs: Vec<i32> = descendants(&ours).into_iter().chain(helpers(&ours)).collect();
        there.retain(|w| !theirs.contains(&w.pid));
    }
    let before = HOLD.lock().unwrap().take().map(|(_, seen)| seen).unwrap_or_default();
    {
        let mut homes = HOMES.lock().unwrap();
        homes.retain(|(id, _)| there.iter().any(|w| w.id == *id)); // a window no longer lent needs no place kept
        for window in &there {
            if let Some(was) = before.iter().find(|w| w.id == window.id && !middle_on(&w.frame)) {
                if !homes.iter().any(|(id, _)| *id == window.id) {
                    homes.push((window.id, was.frame));
                }
            }
        }
    }
    let mut lent: Vec<Process> = Vec::new();
    for window in &there {
        if let Some(found) = process(window.pid) {
            if !lent.contains(&found) {
                lent.push(found);
            }
        }
    }
    let pids = lent.iter().map(|process| process.pid).collect();
    *LENT.lock().unwrap() = lent;
    pids
}

/// The end of every loan, as the Agent screen ends: the lent windows go back
/// to your screen first, where they were (`send_home`), before the display
/// goes and macOS puts them wherever it likes.
unsafe fn give_back_all(display: u32) {
    *HOLD.lock().unwrap() = None;
    // Each lent app the checked way first (`send_away`): a window that does not go at once is put
    // again, and one whose app keeps it on its screen is moved while the app is hidden (VLC, seen).
    for pid in lent_now() {
        let _ = send_away(display, pid);
    }
    LENT.lock().unwrap().clear();
    send_home(display, &windows_on_screen());
}

/// The other half of the keeper. The Agent screen is the agent's alone: a
/// window of an app this program did not start is yours, and has no place on
/// it. It gets there all the same, three ways (all seen, 2026-11-29):
///   - macOS opens a new app's window on the display it holds for the current
///     one, the one with the live menu bar. That is the Agent screen once an
///     app of the agent was in front for a moment and nothing of yours took
///     the front back with a window: a browser comes in front by itself when
///     it starts (Brave), and then every app you opened came up there until
///     the Agent screen was gone;
///   - you open an app the agent has open too: macOS goes to the copy that
///     runs, the agent's, and the current display goes with it;
///   - an app comes up where its window last was, and that was on the Agent
///     screen when the agent used it last (Dictionary).
/// So every ordinary window on show on the Agent screen that is not of a
/// started app, nor of something such an app started, is moved to a screen of
/// yours through Accessibility: the screen your pointer is on, to the place it
/// had on the Agent screen, made smaller when it does not fit there. It is
/// not brought in front and nothing else of your app is touched. One that will
/// not move is tried HOME_TRIES rounds and then left.
unsafe fn send_home(display: u32, windows: &[Window]) {
    // A command you allowed is running (`hold`): what it puts here waits for `lend`.
    {
        let mut hold = HOLD.lock().unwrap();
        match hold.as_ref() {
            Some((since, _)) if since.elapsed() < HOLD_LIMIT => return,
            Some(_) => *hold = None,
            None => {}
        }
    }
    let bounds = CGDisplayBounds(display);
    let mut ours: Vec<i32> = started_apps().iter().map(|app| app.process.pid).collect();
    ours.extend(lent_now()); // a lent app's windows stay, and what it started (its dialogs)
    let on_it = |w: &&Window| {
        let frame = &w.frame;
        w.layer == 0 && !ours.contains(&w.pid) && w.pid != std::process::id() as i32
            && holds(&bounds, frame.origin.x + frame.size.width / 2.0, frame.origin.y + frame.size.height / 2.0)
    };
    let mut strays: Vec<&Window> = windows.iter().filter(on_it).collect();
    strays.retain(|w| real(w));
    let mut tried = STRAYS.lock().unwrap();
    tried.retain(|(id, _)| strays.iter().any(|w| w.id == *id)); // gone from the display: forgotten
    if strays.is_empty() {
        return;
    }
    // What the agent's apps started themselves is the agent's too. Asked only now: it reads every process.
    let theirs: Vec<i32> = descendants(&ours).into_iter().chain(helpers(&ours)).collect();
    strays.retain(|w| !theirs.contains(&w.pid));
    // Your screen: the one your pointer is on, else your main one.
    let at = pointer();
    let yours: Vec<u32> = displays().into_iter().filter(|&other| other != display).collect();
    let Some(&home) = yours.iter().find(|&&other| holds(&CGDisplayBounds(other), at.x, at.y))
        .or(yours.iter().find(|&&other| other == CGMainDisplayID())).or(yours.first()) else { return };
    let screen = CGDisplayBounds(home);
    let room = Size { width: screen.size.width - 20.0, height: screen.size.height - MENU_BAR - 20.0 };
    for stray in strays {
        let rounds = tried.iter().find(|(id, _)| *id == stray.id).map_or(0, |(_, rounds)| *rounds);
        if rounds >= HOME_TRIES {
            continue;
        }
        let app = Cf(AXUIElementCreateApplication(stray.pid));
        AXUIElementSetMessagingTimeout(app.0, 0.5); // an app of yours that does not answer must not hold the keeper up
        let same = |frame: Rect| (frame.origin.x - stray.frame.origin.x).abs() < 3.0 && (frame.origin.y - stray.frame.origin.y).abs() < 3.0
            && (frame.size.width - stray.frame.size.width).abs() < 3.0 && (frame.size.height - stray.frame.size.height).abs() < 3.0;
        let mut moved = false;
        // a window that was lent goes back where it was on your screen (`lend`)
        let back_to = HOMES.lock().unwrap().iter().find(|(id, _)| *id == stray.id).map(|(_, frame)| *frame);
        let window = ax_list(app.0, "AXWindows").into_iter().find(|window| ax_frame(window.0).is_some_and(same));
        if let (Some(window), Some(back_to)) = (&window, back_to) {
            let size = Cf(AXValueCreate(AX_SIZE, &back_to.size as *const Size as *const c_void));
            ax_set(window.0, "AXSize", size.0);
            let value = Cf(AXValueCreate(AX_POINT, &back_to.origin as *const Point as *const c_void));
            moved = ax_set(window.0, "AXPosition", value.0) == 0;
        } else if let Some(window) = &window {
            let mut size = stray.frame.size;
            if size.width > room.width || size.height > room.height {
                size = Size { width: size.width.min(room.width), height: size.height.min(room.height) };
                let value = Cf(AXValueCreate(AX_SIZE, &size as *const Size as *const c_void));
                ax_set(window.0, "AXSize", value.0);
            }
            // the place it had on the Agent screen, kept inside your screen
            let (left, top) = (screen.origin.x + 10.0, screen.origin.y + MENU_BAR);
            let to = Point {
                x: (screen.origin.x + stray.frame.origin.x - bounds.origin.x).min(screen.origin.x + screen.size.width - size.width - 10.0).max(left),
                y: (screen.origin.y + stray.frame.origin.y - bounds.origin.y).min(screen.origin.y + screen.size.height - size.height - 10.0).max(top),
            };
            let value = Cf(AXValueCreate(AX_POINT, &to as *const Point as *const c_void));
            moved = ax_set(window.0, "AXPosition", value.0) == 0;
        }
        tried.retain(|(id, _)| *id != stray.id);
        if moved && back_to.is_some() {
            HOMES.lock().unwrap().retain(|(id, _)| *id != stray.id);
            let _ = writeln!(std::io::stderr(), "{} (process {}) was lent to the agent: its window is back where it was on your screen", app_name(stray.pid), stray.pid);
        } else if moved {
            let name = app_name(stray.pid);
            saw(format!("a window of {name}, which the agent did not start, came up on the Agent screen: it was sent to your screen"));
            let _ = writeln!(std::io::stderr(), "{name} (process {}) is not the agent's: its window on the Agent screen was sent to your screen", stray.pid);
        } else {
            tried.push((stray.id, rounds + 1));
        }
    }
}

// ---- the exchange: an app goes to your screen and comes back, and a window of yours comes here
//
// The agent's app_exchange (AutoCua/mac/controller/view.py) asks you first. Its three orders:
// `send`: an app on the Agent screen goes to your screen, every window of it, for something
// you do in it yourself (an app of yours that was lent goes back to you for good); `back`:
// it comes back, each window where it was; `take`: a window of an app of yours comes onto
// the Agent screen and its app is lent to the agent (`lend`).
// Every one moves the windows through Accessibility, reads each place back, and then asks
// the window server's own list whether the window is where it should be, and puts it again
// when it is not. One that will not go is put back where it was and the order answers with
// an error: nothing is left half way.

/// One round of the watcher, or one exchange: never both at a time.
static ROUND: Mutex<()> = Mutex::new(());

/// A window that went to your screen with its app: the window itself, kept
/// (a retained AXUIElementRef), its id in the window server's list when this
/// macOS gives it, and its place on the Agent screen. The window is kept
/// because Accessibility lists only the windows of the Space that is up: when
/// your screen shows another one (an app of yours in full screen), the app's
/// window is in no list, and could not be found to bring it back (seen).
struct SentWindow {
    window: usize,
    id: Option<u32>,
    home: Rect,
}

/// An app that is with you now (`send_away`): its process and its windows.
struct Away {
    process: Process,
    windows: Vec<SentWindow>,
}

static AWAY: Mutex<Vec<Away>> = Mutex::new(Vec::new());

/// How long an exchange puts its windows again, until the window server's list has each at its new place.
const EXCHANGE_WAIT: f64 = 5.0;
/// One round of that: so long the list is looked at before the windows that are not there are put again.
const EXCHANGE_ROUND: f64 = 1.0;
/// How long a window gets to come out of full screen, or out of the Dock, before it is moved.
const UNFOLD_WAIT: f64 = 4.0;
/// How long a window is set again until it stays at its new place and size (`put`).
const PUT_WAIT: f64 = 0.8;
/// The time between two looks at a window that was put somewhere (`put`).
const PUT_LOOK: f64 = 0.04;

/// The window server's id of a window Accessibility gave. None when this macOS does not say.
unsafe fn window_id(window: Id) -> Option<u32> {
    let ask = std::mem::transmute::<*mut c_void, WindowOfElement>(private_function("_AXUIElementGetWindow")?);
    let mut id = 0u32;
    if ask(window, &mut id) == 0 && id != 0 { Some(id) } else { None }
}

/// Whether an element says yes to a yes-or-no attribute (AXFullScreen, AXMinimized).
unsafe fn ax_is(element: Id, name: &str) -> bool {
    ax_get(element, name)
        .is_some_and(|value| CFGetTypeID(value.0) == CFBooleanGetTypeID() && CFBooleanGetValue(value.0) != 0)
}

fn middle_on(screen: &Rect, frame: &Rect) -> bool {
    holds(screen, frame.origin.x + frame.size.width / 2.0, frame.origin.y + frame.size.height / 2.0)
}

fn same_frame(a: &Rect, b: &Rect) -> bool {
    (a.origin.x - b.origin.x).abs() < 3.0 && (a.origin.y - b.origin.y).abs() < 3.0
        && (a.size.width - b.size.width).abs() < 3.0 && (a.size.height - b.size.height).abs() < 3.0
}

/// Whether Accessibility calls it a window. An app lists more than that among
/// its windows: Finder its desktop on every display, a scroll area (seen).
unsafe fn is_window(window: Id) -> bool {
    ax_text(window, "AXRole").is_some_and(|role| role == "AXWindow")
}

/// A window that can be moved: a window, whose place can be set. One in full
/// screen cannot until it is out (`unfold`).
unsafe fn movable(window: Id) -> bool {
    let name = Cf(cf_string("AXPosition"));
    let mut settable = 0u8;
    is_window(window) && AXUIElementIsAttributeSettable(window, name.0, &mut settable) == 0 && settable != 0
}

/// The Agent screen shows its desktop. A window in full screen there has a
/// Space of its own, and a window put onto the Agent screen meanwhile lands
/// on the desktop behind it, on show nowhere (seen). So a window of the
/// agent's apps, or of an app lent to it, that is in full screen there is
/// brought out first.
unsafe fn desktop_up(display: u32) {
    let bounds = CGDisplayBounds(display);
    let mut theirs: Vec<i32> = started_apps().iter()
        .filter(|app| alive(&app.process) && app.stage != Stage::WithYou).map(|app| app.process.pid).collect();
    theirs.extend(lent_now());
    for pid in theirs {
        for window in app_windows(pid) {
            if ax_is(window.0, "AXFullScreen") && ax_frame(window.0).is_some_and(|frame| middle_on(&bounds, &frame)) {
                unfold(window.0);
            }
        }
    }
}

/// A window in full screen has a Space of its own and one in the Dock has no
/// place: neither can be moved. It is brought out first, and waited for: it
/// is out when the window server's list has it at the place the app says,
/// no longer the whole screen, for three looks one after the other. (Its way
/// out is drawn for most of a second, and a place set meanwhile is lost: seen.)
unsafe fn unfold(window: Id) {
    for folded in ["AXFullScreen", "AXMinimized"] {
        if !ax_is(window, folded) {
            continue;
        }
        let filled = ax_frame(window); // in full screen: the whole screen
        ax_set(window, folded, FALSE);
        let id = window_id(window);
        let late = Instant::now() + Duration::from_secs_f64(UNFOLD_WAIT);
        let (mut was, mut stays) = (None::<Rect>, 0);
        while Instant::now() < late {
            sleep(0.1);
            let now = ax_frame(window);
            let out = !ax_is(window, folded) && match (&now, id) {
                (Some(now), Some(id)) => windows_on_screen().iter().any(|w| w.id == id && same_frame(&w.frame, now)),
                (Some(_), None) => true,
                (None, _) => false,
            };
            let moved_out = folded != "AXFullScreen"
                || !matches!((&now, &filled), (Some(now), Some(filled)) if same_frame(now, filled));
            let still = matches!((&was, &now), (Some(a), Some(b)) if same_frame(a, b));
            stays = if out && moved_out && still { stays + 1 } else { 0 };
            if stays >= 3 {
                break;
            }
            was = now;
        }
    }
}

/// Put a window at a place, with a size when one is given, and read it back
/// until it stays: true when it is at the place. The size is set on both
/// sides of the move. Before it, as a size set right after a jump to another
/// screen does not hold: the app takes the size it had when it jumped back
/// (seen with TextEdit: 574 wide asked, 586 as before a moment later). After
/// it, as a size is cut to the screen the window is on, so a window can only
/// grow for a bigger screen once it is there. Then the place again, which
/// the size may have shifted. It is there when two looks PUT_LOOK apart both
/// find it so; until then it is set again, for PUT_WAIT at the longest. An
/// app that keeps to a size of its own keeps it: the place alone decides.
unsafe fn put(window: Id, to: Point, size: Option<Size>) -> bool {
    let at = Cf(AXValueCreate(AX_POINT, &to as *const Point as *const c_void));
    let wanted = size.map(|size| Cf(AXValueCreate(AX_SIZE, &size as *const Size as *const c_void)));
    let set = || {
        if let Some(wanted) = &wanted {
            ax_set(window, "AXSize", wanted.0);
        }
        ax_set(window, "AXPosition", at.0);
        if let Some(wanted) = &wanted {
            ax_set(window, "AXSize", wanted.0);
            ax_set(window, "AXPosition", at.0);
        }
    };
    let late = Instant::now() + Duration::from_secs_f64(PUT_WAIT);
    let mut stays = 0;
    set();
    loop {
        sleep(PUT_LOOK);
        let now = ax_frame(window);
        let there = now.is_some_and(|now| (now.origin.x - to.x).abs() < 3.0 && (now.origin.y - to.y).abs() < 3.0);
        let fits = now.is_some_and(|now| size.is_none_or(|size| {
            (now.size.width - size.width).abs() < 3.0 && (now.size.height - size.height).abs() < 3.0
        }));
        if there && fits {
            stays += 1;
            if stays >= 2 {
                return true;
            }
            continue;
        }
        stays = 0;
        if Instant::now() >= late {
            return there;
        }
        set();
    }
}

/// One window of an exchange: the window (kept by the one who asks), its id
/// in the window server's list when this macOS gives it, and the place and
/// the size it is to get.
struct Move {
    window: Id,
    id: Option<u32>,
    to: Point,
    size: Option<Size>,
}

/// Put every window of the app `pid` at its place, and look at the window
/// server's list until each is where `arrived` wants it: on show there. One
/// that is on show nowhere counts by the place its app says, unless `on_show`
/// asks for it on show: on a screen of yours the desktop may not be up (an
/// app of yours in full screen), and a macOS may give no ids. Those that are
/// not there are put again, round after round, for EXCHANGE_WAIT at the
/// longest: a window on its way between two Spaces takes no place until it
/// is through. From the second round on the app is hidden while its window
/// is put, and shown again: an app may keep its window on the screen it is
/// on, and then it stops at that screen's edge (seen with VLC, whose window
/// would not go up from the Agent screen to a screen above it); a hidden
/// window is on no screen, and goes. Then every window has to be there still
/// a moment later. Gives the windows that did not arrive, by their number in
/// `moves`: none when all went well.
unsafe fn put_all(pid: i32, moves: &[Move], arrived: &dyn Fn(&Rect) -> bool, on_show: bool) -> Vec<usize> {
    let late = Instant::now() + Duration::from_secs_f64(EXCHANGE_WAIT);
    let missing_now = |among: &[usize]| -> Vec<usize> {
        let listed = windows_on_screen();
        among.iter().copied().filter(|&n| {
            let shown = moves[n].id.and_then(|id| listed.iter().find(|w| w.id == id));
            let there = match shown {
                Some(shown) => arrived(&shown.frame),
                None => !(on_show && moves[n].id.is_some()) && ax_frame(moves[n].window).is_some_and(|frame| arrived(&frame)),
            };
            !there
        }).collect()
    };
    let all: Vec<usize> = (0..moves.len()).collect();
    let mut missing = all.clone();
    let mut rounds = 0;
    loop {
        let hidden = rounds > 0 && !missing.is_empty();
        if hidden {
            hide_app(pid);
            sleep(0.3);
        }
        for &n in &missing {
            put(moves[n].window, moves[n].to, moves[n].size);
        }
        if hidden {
            show_app(pid);
            sleep(0.3);
        }
        rounds += 1;
        let round = Instant::now() + Duration::from_secs_f64(EXCHANGE_ROUND);
        loop {
            missing = missing_now(&all);
            if missing.is_empty() || Instant::now() >= round {
                break;
            }
            sleep(0.05);
        }
        if missing.is_empty() {
            sleep(0.15); // and it stays: a window that jumps back is put again
            missing = missing_now(&all);
            if missing.is_empty() {
                return missing;
            }
        }
        if Instant::now() >= late {
            return missing;
        }
    }
}

/// The screen of yours an app goes to: the one your pointer is on, else your main one.
unsafe fn your_screen(display: u32) -> Option<Rect> {
    let at = pointer();
    let yours: Vec<u32> = displays().into_iter()
        .filter(|&other| other != display && CGDisplayVendorNumber(other) != AGENT_VENDOR).collect();
    yours.iter().find(|&&other| holds(&CGDisplayBounds(other), at.x, at.y))
        .or(yours.iter().find(|&&other| other == CGMainDisplayID())).or(yours.first())
        .map(|&home| CGDisplayBounds(home))
}

/// Where a window of the Agent screen goes on a screen of yours: the place it
/// had on the Agent screen, kept inside your screen and below its menu bar,
/// and made smaller when it does not fit there (`send_home` does the same).
fn place_on_yours(frame: &Rect, from: &Rect, screen: &Rect) -> (Point, Option<Size>) {
    let room = Size { width: screen.size.width - 20.0, height: screen.size.height - MENU_BAR - 20.0 };
    let size = Size { width: frame.size.width.min(room.width), height: frame.size.height.min(room.height) };
    let cut = size.width != frame.size.width || size.height != frame.size.height;
    let to = Point {
        x: (screen.origin.x + frame.origin.x - from.origin.x).min(screen.origin.x + screen.size.width - size.width - 10.0)
            .max(screen.origin.x + 10.0),
        y: (screen.origin.y + frame.origin.y - from.origin.y).min(screen.origin.y + screen.size.height - size.height - 10.0)
            .max(screen.origin.y + MENU_BAR),
    };
    (to, cut.then_some(size))
}

/// The windows of an app that are on the Agent screen and can be moved, each
/// brought out of full screen or out of the Dock first, with its place.
/// Only those: of an app of yours, a window on your own screen is not touched.
unsafe fn movable_here(pid: i32, bounds: &Rect) -> Vec<(Cf, Rect)> {
    let mut here = Vec::new();
    for round in 0..3 {
        for window in app_windows(pid) {
            if !ax_frame(window.0).is_some_and(|frame| middle_on(bounds, &frame)) || !is_window(window.0) {
                continue;
            }
            unfold(window.0);
            if let Some(frame) = ax_frame(window.0).filter(|frame| middle_on(bounds, frame) && movable(window.0)) {
                here.push((window, frame));
            }
        }
        // An app that is busy gives no list for a moment: asked again while the window server shows a window of it here.
        let shows = windows_on_screen().iter().any(|w| w.pid == pid && w.layer == 0 && real(w) && middle_on(bounds, &w.frame));
        if !here.is_empty() || !shows || round == 2 {
            break;
        }
        sleep(0.3);
    }
    here
}

/// The order `send`: the app `pid` of the Agent screen goes to your screen
/// with every window it has here. One this program started is yours to work
/// in until the order `back`: the keeper and the watcher leave it alone
/// meanwhile (Stage::WithYou), and the answer is "sent" and how many windows
/// went. One of yours that was lent to the agent goes back where it was on
/// your screen and is lent no longer: the answer is "returned" and how many.
/// It is not brought in front: the one who asked does that.
unsafe fn send_away(display: u32, pid: i32) -> Res<String> {
    let _round = ROUND.lock().unwrap_or_else(|broken| broken.into_inner());
    let Some(process) = process(pid) else { return Err(format!("process {pid} has ended")) };
    let started = started_apps().into_iter().rev().find(|app| app.process == process);
    let lent = LENT.lock().unwrap().contains(&process);
    if started.is_none() && !lent {
        return Err(format!("process {pid} is no app on the Agent screen"));
    }
    if AWAY.lock().unwrap().iter().any(|away| away.process == process) {
        return Err(format!("{} is on your screen already", app_name(pid)));
    }
    if AXIsProcessTrusted() == 0 {
        return Err("Accessibility is not allowed for the Agent screen program: it cannot move a window".to_string());
    }
    let name = started.as_ref().map(|app| app.name.clone()).unwrap_or_else(|| app_name(pid));
    if started.as_ref().is_some_and(|app| matches!(app.stage, Stage::Starting | Stage::Hidden)) {
        return Err(format!("{name} has no window yet"));
    }
    let Some(screen) = your_screen(display) else { return Err("there is no screen of yours to send it to".to_string()) };
    let bounds = CGDisplayBounds(display);
    if started.is_some() {
        show_app(pid); // one that was hidden because it came in front: it is wanted in front now
    }
    let windows = movable_here(pid, &bounds);
    if windows.is_empty() {
        return Err(format!("{name} has no window on the Agent screen"));
    }
    if started.is_some() {
        set_stage(pid, Stage::WithYou);
    }
    let lent_homes = HOMES.lock().unwrap().clone();
    let moves: Vec<Move> = windows.iter().map(|(window, frame)| {
        let id = window_id(window.0);
        // a window that was yours before it was lent goes where it was on your screen
        let home = id.and_then(|id| lent_homes.iter().find(|(known, _)| *known == id).map(|(_, home)| *home));
        let (to, size) = match home {
            Some(home) => (home.origin, Some(home.size)),
            None => place_on_yours(frame, &bounds, &screen),
        };
        Move { window: window.0, id, to, size }
    }).collect();
    let yours = your_screens();
    let stuck = put_all(pid, &moves, &|frame| yours.iter().any(|screen| middle_on(screen, frame)), false);
    if !stuck.is_empty() {
        // Nothing half way: every window is put where it was.
        let back: Vec<Move> = windows.iter().zip(&moves).map(|((window, frame), went)| {
            Move { window: window.0, id: went.id, to: frame.origin, size: Some(frame.size) }
        }).collect();
        put_all(pid, &back, &|frame| middle_on(&bounds, frame), false);
        if started.is_some() {
            set_stage(pid, Stage::Shown);
        }
        expect_window();
        eprintln!("{name} (process {pid}): {} of its {} window(s) would not move to your screen", stuck.len(), moves.len());
        return Err(format!("a window of {name} would not move to your screen: it is on the Agent screen as before"));
    }
    let went: Vec<u32> = moves.iter().filter_map(|went| went.id).collect();
    if started.is_none() {
        // Yours again: the loan of this app ends here, and its places on your screen need no keeping.
        LENT.lock().unwrap().retain(|other| *other != process);
        HOMES.lock().unwrap().retain(|(id, _)| !went.contains(id));
        eprintln!("{name} (process {pid}) was lent to the agent: it is back on your screen, {} window(s)", moves.len());
        return Ok(format!("returned {}", moves.len()));
    }
    let kept = windows.iter().zip(&moves)
        .map(|((window, frame), went)| SentWindow { window: CFRetain(window.0) as usize, id: went.id, home: *frame }).collect();
    AWAY.lock().unwrap().push(Away { process, windows: kept });
    eprintln!("{name} (process {pid}) was sent to your screen: {} window(s), until it is taken back", moves.len());
    Ok(format!("sent {}", moves.len()))
}

/// The keeper's round for an app that is with you: a window of it that comes
/// up on the Agent screen meanwhile (an app opens a window where its last one
/// was) follows it to your screen, where you can reach it.
unsafe fn follow_away(display: u32, pid: i32, windows: &[Window]) {
    let bounds = CGDisplayBounds(display);
    if !windows.iter().any(|w| w.pid == pid && w.layer == 0 && real(w) && middle_on(&bounds, &w.frame)) {
        return;
    }
    let Some(screen) = your_screen(display) else { return };
    for window in app_windows(pid) {
        if let Some(frame) = ax_frame(window.0).filter(|frame| middle_on(&bounds, frame) && movable(window.0)) {
            let (to, size) = place_on_yours(&frame, &bounds, &screen);
            put(window.0, to, size);
        }
    }
}

/// The order `back`: the app `pid` that was sent to you comes back onto the
/// Agent screen. A window that went comes back to the place and the size it
/// had here, and one the app opened on your screen meanwhile comes too, to
/// a free place. The app is the agent's again from here (Stage::Shown: the
/// keeper and the watcher have it back). Gives how many windows came, or
/// "gone" when it has ended. An app that is not away is no error: there is
/// nothing to do.
unsafe fn come_back(display: u32, pid: i32) -> Res<String> {
    let _round = ROUND.lock().unwrap_or_else(|broken| broken.into_inner());
    let away = {
        let mut all = AWAY.lock().unwrap();
        match all.iter().position(|away| away.process.pid == pid) {
            Some(n) => all.remove(n),
            None => return Ok("back 0".to_string()),
        }
    };
    let kept: Vec<(Cf, Option<u32>, Rect)> = away.windows.iter()
        .map(|known| (Cf(known.window as Id), known.id, known.home)).collect(); // let go of when this ends
    if !alive(&away.process) {
        return Ok("back gone".to_string());
    }
    let name = started_apps().into_iter().rev().find(|app| app.process == away.process)
        .map(|app| app.name).unwrap_or_else(|| app_name(pid));
    let bounds = CGDisplayBounds(display);
    show_app(pid); // one you hid meanwhile: it comes out, and its windows can be told
    desktop_up(display);
    let ours: Vec<i32> = started_apps().iter().map(|app| app.process.pid).collect();
    let mut taken: Vec<Rect> = windows_on_screen().iter()
        .filter(|w| w.layer == 0 && ours.contains(&w.pid) && real(w) && middle_on(&bounds, &w.frame)).map(|w| w.frame).collect();
    let mut moves: Vec<Move> = Vec::new();
    // The windows that went, each back to the place and the size it had here. One you closed has no place.
    for (window, id, home) in &kept {
        unfold(window.0); // you may have put it in full screen, or in the Dock
        let Some(frame) = ax_frame(window.0) else { continue };
        if !middle_on(&bounds, &frame) {
            moves.push(Move { window: window.0, id: *id, to: home.origin, size: Some(home.size) });
        }
    }
    // The ones it opened while it was with you, as far as Accessibility lists them now: each to a free
    // place here, made smaller when it does not fit. (One it lists later, the keeper brings.)
    let listed = app_windows(pid);
    for window in &listed {
        let id = window_id(window.0);
        if kept.iter().any(|(known, known_id, _)| (id.is_some() && *known_id == id) || CFEqual(known.0, window.0) != 0)
            || !is_window(window.0) {
            continue;
        }
        unfold(window.0);
        let Some(frame) = ax_frame(window.0) else { continue };
        if middle_on(&bounds, &frame) || !movable(window.0) {
            continue; // here already, or no window that moves
        }
        let room = Size { width: bounds.size.width - 40.0, height: bounds.size.height - MENU_BAR - 34.0 };
        let size = Size { width: frame.size.width.min(room.width), height: frame.size.height.min(room.height) };
        let cut = size.width != frame.size.width || size.height != frame.size.height;
        let to = free_place(&bounds, size, &taken);
        taken.push(Rect { origin: to, size });
        moves.push(Move { window: window.0, id, to, size: cut.then_some(size) });
    }
    let stuck = put_all(pid, &moves, &|frame| middle_on(&bounds, frame), true);
    set_stage(pid, Stage::Shown); // from here the keeper moves what is still on your screen, every round
    raise(pid); // on top of the others here, as the app the agent was working in
    expect_window();
    if !stuck.is_empty() {
        return Err(format!("{} window(s) of {name} would not come back onto the Agent screen", stuck.len()));
    }
    eprintln!("{name} (process {pid}) is back on the Agent screen: {} window(s)", moves.len());
    Ok(format!("back {}", moves.len()))
}

/// The order `take`: the window `id` of an app of yours, on your screen,
/// comes onto the Agent screen, to a free place there (made smaller when it
/// does not fit), and its app is lent to the agent as `lend` lends: its place
/// on your screen is kept, and it goes back there when the loan ends
/// (`send_home`, or the order `send`). Gives the lent apps' process ids.
unsafe fn take_window(display: u32, id: u32) -> Res<String> {
    let _round = ROUND.lock().unwrap_or_else(|broken| broken.into_inner());
    let before = windows_on_screen();
    let Some(wanted) = before.iter().copied().find(|w| w.id == id) else {
        return Err(format!("window {id} is not on show"));
    };
    let pid = wanted.pid;
    let ours: Vec<i32> = started_apps().iter().map(|app| app.process.pid).collect();
    if ours.contains(&pid) || pid == std::process::id() as i32
        || descendants(&ours).into_iter().chain(helpers(&ours)).any(|theirs| theirs == pid) {
        return Err(format!("window {id} is of an app on the Agent screen already"));
    }
    if AXIsProcessTrusted() == 0 {
        return Err("Accessibility is not allowed for the Agent screen program: it cannot move a window".to_string());
    }
    let name = app_name(pid);
    let bounds = CGDisplayBounds(display);
    let app = ax_app(pid);
    // by its id, and where this macOS gives none, by its place; an app that is busy gives no list for a moment
    let (mut listed, mut found) = (Vec::new(), None);
    for round in 0..4 {
        listed = ax_list(app.0, "AXWindows");
        found = listed.iter().position(|window| window_id(window.0) == Some(id))
            .or_else(|| listed.iter().position(|window| window_id(window.0).is_none()
                && ax_frame(window.0).is_some_and(|frame| same_frame(&frame, &wanted.frame))));
        if found.is_some() || round == 3 {
            break;
        }
        sleep(0.3);
    }
    let Some(window) = found.map(|n| &listed[n]) else {
        return Err(format!("{name} does not give its window to Accessibility: it cannot be moved"));
    };
    if !is_window(window.0) {
        return Err(format!("that window of {name} cannot be moved"));
    }
    unfold(window.0);
    if !movable(window.0) {
        return Err(format!("that window of {name} cannot be moved"));
    }
    desktop_up(display);
    let Some(frame) = ax_frame(window.0) else { return Err(format!("{name} does not say where its window is")) };
    if middle_on(&bounds, &frame) {
        return Err(format!("that window of {name} is on the Agent screen already"));
    }
    let room = Size { width: bounds.size.width - 40.0, height: bounds.size.height - MENU_BAR - 34.0 };
    let size = Size { width: frame.size.width.min(room.width), height: frame.size.height.min(room.height) };
    let cut = size.width != frame.size.width || size.height != frame.size.height;
    let taken: Vec<Rect> = before.iter()
        .filter(|w| w.layer == 0 && real(w) && middle_on(&bounds, &w.frame)).map(|w| w.frame).collect();
    let to = free_place(&bounds, size, &taken);
    // As a command you allowed (`hold`): the window's place on your screen is kept by `lend`.
    let mut seen = before.clone();
    if let Some(known) = seen.iter_mut().find(|w| w.id == id) {
        known.frame = frame; // where it is now it is out of full screen or out of the Dock
    }
    *HOLD.lock().unwrap() = Some((Instant::now(), seen));
    let there = put_all(pid, &[Move { window: window.0, id: Some(id), to, size: cut.then_some(size) }],
                        &|frame| middle_on(&bounds, frame), true).is_empty();
    let lent = if there { lend(display) } else { Vec::new() };
    if !lent.contains(&pid) {
        // Not on show on the Agent screen: it goes back where it was, and nothing is lent that was not before.
        *HOLD.lock().unwrap() = None;
        let yours = your_screens();
        put_all(pid, &[Move { window: window.0, id: Some(id), to: frame.origin, size: Some(frame.size) }],
                &|frame| yours.iter().any(|screen| middle_on(screen, frame)), false);
        return Err(format!("the window of {name} would not move onto the Agent screen: it is on your screen as before"));
    }
    eprintln!("{name} (process {pid}) is lent to the agent: its window {id} is on the Agent screen");
    Ok(format!("lent {}", lent.iter().map(|pid| pid.to_string()).collect::<Vec<_>>().join(" ")))
}

/// Remember something the watcher saw.
fn saw(what: String) {
    let mut seen = SEEN.lock().unwrap();
    match seen.iter_mut().find(|(known, _)| *known == what) {
        Some((_, times)) => *times += 1,
        None => seen.push((what, 1)),
    }
}

/// One round of the watcher: is a started app the front app, or has one
/// your keyboard. Neither should ever be, and what is seen is remembered for
/// the report, as the keeper remembers a window on your screen. What lasts
/// less than the time between two rounds can be missed.
///
/// Your app, the last one that was in front, gets the front back at once
/// (`give_front`), and the agent's app stays on show where it is, so the agent
/// works on in it. Seen: Brave comes in front by itself after a drop, and for
/// each link it is handed. An app whose windows are not on the display yet is
/// hidden as well.
///
/// So is one that puts itself in front again and again, each time right after
/// it was sent back: it would have your keyboard every other round. It is
/// shown again after 2 seconds, then after 4, and so on up to 64: no app stays
/// hidden for good.
///
/// A program the agent just started has the front before it has a window, as
/// macOS gives it to what it opens. It is no app of the agent yet (`adopt`),
/// and your app gets the front back all the same: with the front, its window
/// would take your screen out of full screen, to the desktop it is on (seen).
unsafe fn look() {
    static YOURS: Mutex<Option<Serial>> = Mutex::new(None);
    let (front, keyboard) = (front_serial(), keyboard_process());
    let front_pid = front.and_then(|serial| pid_of(&serial));
    let apps = started_apps();
    let here: Vec<i32> = apps.iter().filter(|app| app.stage != Stage::WithYou).map(|app| app.process.pid).collect();
    let mut yours = YOURS.lock().unwrap();
    if let Some(pid) = front_pid.filter(|pid| !here.contains(pid)) {
        let with_you = apps.iter().any(|app| app.process.pid == pid);
        if with_you || started_by(pid, &GROUPS.lock().unwrap().live, &here).is_none() {
            if !process(pid).is_some_and(|program| just_started(&program)) {
                *yours = front; // one that has just started may still turn out to be the agent's
            }
        } else {
            saw(format!("{} was the front app", app_name(pid)));
            expect_window(); // its first window comes next
            if let Some(yours) = yours.filter(|yours| !is_hidden(yours)) {
                give_front(&yours, pid);
            }
        }
    }
    for app in apps {
        let pid = app.process.pid;
        if !alive(&app.process) || app.stage == Stage::WithYou {
            continue; // with you (`send_away`), in front is where it should be
        }
        let since = app.back.map_or(f64::MAX, |at| at.elapsed().as_secs_f64());
        if front_pid == Some(pid) {
            saw(format!("{} was the front app", app.name));
            if app.stage != Stage::Shown {
                // `start` is still busy with it, and shows it when its windows are on the display.
                // One that is hidden until it has a window is shown by the keeper, with its
                // windows on the display: shown from here it would come up where they are now.
                // Before the front is given: from then on `start` shows it, and this would come after.
                hide_app(pid);
            }
            // Not to an app you just hid (Cmd+H): macOS gave the front on to the next app, and yours would come back.
            let given = yours.is_some_and(|yours| !is_hidden(&yours) && give_front(&yours, pid));
            if app.stage == Stage::Shown {
                let again = if since < INSISTS { app.again + 1 } else { 0 };
                let stays = given && again < SENT_BACK;
                if !stays {
                    hide_app(pid);
                }
                sent_back(pid, if stays { Stage::Shown } else { Stage::Returning }, again);
                let then = if stays { "your app has the front back" } else { "it is hidden for a while" };
                eprintln!("{} (process {pid}) came in front of your apps: {then}", app.name);
            }
        } else if app.stage == Stage::Returning
            && (app.again < SENT_BACK || since >= (2u32 << (app.again - SENT_BACK).min(5)) as f64)
        {
            show_app(pid);
            sent_back(pid, Stage::Shown, app.again);
        }
        if keyboard == Some(pid) {
            saw(format!("{} had your keyboard", app.name));
        }
    }
}

/// Note that an app was sent back from the front now, or shown again.
fn sent_back(pid: i32, stage: Stage, again: u32) {
    if let Some(app) = APPS.lock().unwrap().iter_mut().rev().find(|app| app.process.pid == pid) {
        (app.stage, app.back, app.again) = (stage, Some(Instant::now()), again);
    }
}

/// Start the watcher and the keeper: one thread that looks every
/// WATCH_EVERY seconds, for as long as this program runs. It asks macOS for
/// the windows on screen once a round, and talks to an app only when one of
/// the app's windows has to be moved: an app of the agent whose window is on
/// a screen of yours (`keep`), or an app of yours whose window is on the
/// Agent screen (`send_home`). It is also where Ctrl+C and "kill"
/// end the program while there is no viewer window to close: the apps end
/// first, then the display goes with the program.
fn watch(display: u32) {
    listen(display);
    thread::spawn(move || loop {
        if INTERRUPTED.load(Ordering::SeqCst) && VIEWER.get().is_none() {
            // A start in flight first gets its app to the guard: then none is left that nobody ends.
            let _in_flight = STARTING.lock();
            unsafe {
                give_back_all(display);
                end_all()
            };
            // Not eprintln!: with the terminal gone it would break this thread, and the program would stay.
            let _ = writeln!(std::io::stderr(), "{STOPPED}: the apps on the Agent screen were ended");
            std::process::exit(1);
        }
        unsafe {
            let pool = objc_autoreleasePoolPush();
            // Not while an app changes screens (`send_away`, `come_back`, `take_window`): a round
            // that began before would move its windows back.
            let _round = ROUND.lock().unwrap_or_else(|broken| broken.into_inner());
            let windows = windows_on_screen();
            if read_groups() {
                expect_window(); // a command of the agent's shell has started: what it opens is seen at once
            }
            look(); // before `adopt`: a program that has the front gives it back first. Also with no app: your app is known then
            adopt(&windows); // before `send_home`: what a command or an app of the agent started is not yours
            if !APPS.lock().unwrap().is_empty() {
                keep(display, &windows);
            }
            send_home(display, &windows); // also while the agent has no app: the display is there
            objc_autoreleasePoolPop(pool);
        }
        // one quick round less, in one step: a click that asks for 100 more in between is not lost
        let quick = QUICK_ROUNDS.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |left| left.checked_sub(1)).is_ok();
        sleep(if quick { 0.01 } else { WATCH_EVERY });
    });
}

/// Tell the keeper that a new window may come now that nobody tells of: for
/// the next second it looks every 10 ms. It is for the moments when an app
/// starts, a command of the agent's shell starts, or an app changes screens:
/// the sooner the keeper sees such a window, the shorter it is on your screen.
fn expect_window() {
    QUICK_ROUNDS.store(100, Ordering::Relaxed);
}

/// End every app this program started, and what they started. True when
/// nothing is left. It comes before the Agent screen is given up: macOS
/// moves the windows of a display that goes away onto one that stays, and
/// that would be your screen. Seen with a display of this program's own,
/// looked at every 8 ms: at the end no window of its apps was on show
/// anywhere else, also not when the program was killed and the guard ended
/// them.
unsafe fn end_all() -> bool {
    let apps: Vec<Process> = started_apps().iter().map(|app| app.process).collect();
    end_processes(&apps)
}

/// "still running" or "exited", for an app this program started.
unsafe fn process_state(app: &App) -> String {
    match (alive(&app.process), app.stage) {
        (false, _) => "exited".to_string(),
        (true, Stage::Shown) => "still running".to_string(),
        (true, Stage::Returning) => "still running, hidden for a moment: it came in front of your apps".to_string(),
        (true, Stage::WithYou) => "still running, on your screen: it was sent to you".to_string(),
        (true, _) => "still running, hidden: it has made no window".to_string(),
    }
}

/// (name, MB, what it is) for every started app that runs, for every process
/// one of them started, and for the helpers macOS started for them.
unsafe fn app_memory() -> Vec<(String, f64, &'static str)> {
    let apps: Vec<App> = started_apps().into_iter().filter(|app| alive(&app.process)).collect();
    let pids: Vec<i32> = apps.iter().map(|app| app.process.pid).collect();
    let mut rows = Vec::new();
    for app in &apps {
        if let Some(mb) = footprint_mb(app.process.pid) {
            rows.push((app.name.clone(), mb, ""));
        }
    }
    for (pids, what) in [(descendants(&pids), "started by an app"), (helpers(&pids), "helper from macOS")] {
        for pid in pids {
            if let Some(mb) = footprint_mb(pid) {
                rows.push((process_name(pid), mb, what));
            }
        }
    }
    rows
}

// ---------------------------------------------------------------- windows

/// One window on screen: its id for macOS, the app it belongs to, its layer
/// (0 for an ordinary window, above 0 for a menu or another popup) and its place.
#[derive(Clone, Copy)]
struct Window {
    id: u32,
    pid: i32,
    layer: i32,
    frame: Rect,
}

unsafe fn number_in(dictionary: Id, key: Id) -> i64 {
    let (number, mut value) = (CFDictionaryGetValue(dictionary, key), 0i64);
    if !number.is_null() && CFGetTypeID(number) == CFNumberGetTypeID() {
        CFNumberGetValue(number, NUMBER_I64, &mut value as *mut i64 as *mut c_void);
    }
    value
}

unsafe fn text_in(dictionary: Id, key: Id) -> String {
    let text = CFDictionaryGetValue(dictionary, key);
    if !text.is_null() && CFGetTypeID(text) == CFStringGetTypeID() { rust_string(text) } else { String::new() }
}

/// Every window that is on screen now, on every display, front to back, as
/// macOS's own list has them: no app is asked. With `named`, each comes with
/// the name of its app and its title. macOS gives the titles only with
/// Screen Recording allowed.
unsafe fn listed_windows(named: bool) -> Vec<(Window, String, String)> {
    windows_in(Cf(CGWindowListCopyWindowInfo(ON_SCREEN_ONLY | NO_DESKTOP, 0)), named)
}

/// The windows of a list macOS gave.
unsafe fn windows_in(list: Cf, named: bool) -> Vec<(Window, String, String)> {
    let mut windows = Vec::new();
    if list.0.is_null() {
        return windows;
    }
    for n in 0..CFArrayGetCount(list.0) {
        let about = CFArrayGetValueAtIndex(list.0, n);
        let mut frame = Rect::default();
        let bounds = CFDictionaryGetValue(about, WINDOW_BOUNDS);
        if bounds.is_null() || !CGRectMakeWithDictionaryRepresentation(bounds, &mut frame) {
            continue;
        }
        let window = Window {
            id: number_in(about, WINDOW_NUMBER) as u32,
            pid: number_in(about, WINDOW_OWNER_PID) as i32,
            layer: number_in(about, WINDOW_LAYER) as i32,
            frame,
        };
        let (app, title) = match named {
            true => (text_in(about, WINDOW_OWNER_NAME), text_in(about, WINDOW_NAME)),
            false => Default::default(),
        };
        windows.push((window, app, title));
    }
    windows
}

/// The same without the names: what the input, the keeper and the watcher look at.
unsafe fn windows_on_screen() -> Vec<Window> {
    listed_windows(false).into_iter().map(|(window, _, _)| window).collect()
}

/// The ids of the windows that came since the last call, on show or not. macOS
/// gives the ids of all there are in 0.13 ms, so only the new ones need a
/// closer look. None at the first call.
unsafe fn new_windows() -> Vec<u32> {
    static KNOWN: Mutex<Vec<u32>> = Mutex::new(Vec::new());
    let list = Cf(CGWindowListCreate(ALL_WINDOWS, 0));
    if list.0.is_null() {
        return Vec::new();
    }
    let mut ids: Vec<u32> = (0..CFArrayGetCount(list.0)).map(|n| CFArrayGetValueAtIndex(list.0, n) as usize as u32).collect();
    ids.sort_unstable();
    let mut known = KNOWN.lock().unwrap();
    let first = known.is_empty();
    let new = ids.iter().copied().filter(|id| !first && known.binary_search(id).is_err()).collect();
    *known = ids;
    new
}

/// A window by its id, on show or not. None when there is none of that id, and
/// for a moment after a window came: macOS has its id first, and says a little
/// later whose it is and how large (seen).
unsafe fn window_of(id: u32) -> Option<Window> {
    windows_in(Cf(CGWindowListCopyWindowInfo(THIS_WINDOW, id)), false).into_iter().map(|(window, _, _)| window).next()
}

/// Whether a window is on a desktop, also on one that is not up. A window a
/// program made and never showed is on none (seen). False when this macOS
/// does not say.
unsafe fn on_a_desktop(id: u32) -> bool {
    let (me, ask) = (private_function("SLSMainConnectionID"), private_function("SLSCopySpacesForWindows"));
    let (Some(me), Some(ask)) = (me, ask) else { return false };
    let me = std::mem::transmute::<*mut c_void, Connection>(me)();
    let number = msg!(Id; class("NSNumber"), "numberWithUnsignedInt:", id => u32);
    let one = msg!(Id; class("NSArray"), "arrayWithObject:", number => Id);
    let desktops = Cf(std::mem::transmute::<*mut c_void, DesktopsOf>(ask)(me, 7, one));
    !desktops.0.is_null() && CFArrayGetCount(desktops.0) > 0
}

fn holds(frame: &Rect, x: f64, y: f64) -> bool {
    x >= frame.origin.x && x < frame.origin.x + frame.size.width && y >= frame.origin.y
        && y < frame.origin.y + frame.size.height
}

fn overlap(a: &Rect, b: &Rect) -> bool {
    a.origin.x < b.origin.x + b.size.width && b.origin.x < a.origin.x + a.size.width
        && a.origin.y < b.origin.y + b.size.height && b.origin.y < a.origin.y + a.size.height
}

/// Whether a window is one of the thin strips every app owns along the top
/// of every display: its piece of the menu bar, not a window to click in.
unsafe fn is_menu_bar_piece(window: &Window) -> bool {
    if window.layer != 0 || window.frame.size.height > 60.0 {
        return false;
    }
    displays().iter().any(|&display| {
        let screen = CGDisplayBounds(display);
        screen.origin == window.frame.origin && screen.size.width == window.frame.size.width
    })
}

/// A real window: big enough to see, and not a piece of the menu bar.
unsafe fn real(window: &Window) -> bool {
    window.layer >= 0 && window.frame.size.width >= 4.0 && window.frame.size.height >= 4.0 && !is_menu_bar_piece(window)
}

/// The real windows on show on a display, top first: the ordinary ones
/// (layer 0), each with the name of its app and its title.
unsafe fn windows_on(display: u32) -> Vec<(Window, String, String)> {
    let bounds = CGDisplayBounds(display);
    listed_windows(true).into_iter()
        .filter(|(window, _, _)| window.layer == 0 && real(window) && overlap(&window.frame, &bounds)).collect()
}

/// Whether your screen is locked. Accessibility gives nothing back while it is.
unsafe fn screen_locked() -> bool {
    let session = Cf(CGSessionCopyCurrentDictionary());
    if session.0.is_null() {
        return false;
    }
    let key = Cf(cf_string("CGSSessionScreenIsLocked"));
    let locked = CFDictionaryGetValue(session.0, key.0);
    !locked.is_null() && CFGetTypeID(locked) == CFBooleanGetTypeID() && CFBooleanGetValue(locked) != 0
}

/// The front app as NSWorkspace has it: its process id and its name.
unsafe fn front_app() -> (i32, String) {
    pump(0.05); // NSWorkspace hears of a change through this program's run loop
    let app = msg!(Id; msg!(Id; class("NSWorkspace"), "sharedWorkspace"), "frontmostApplication");
    if app.is_null() {
        return (-1, String::new());
    }
    (msg!(i32; app, "processIdentifier"), rust_string(msg!(Id; app, "localizedName")))
}

/// The process id behind a serial number. None when macOS has none for it.
unsafe fn pid_of(serial: &Serial) -> Option<i32> {
    let to_pid = std::mem::transmute::<*mut c_void, PidOfSerial>(private_function("GetProcessPID")?);
    let mut pid = 0i32;
    if to_pid(serial, &mut pid) != 0 { None } else { Some(pid) }
}

/// The app in front, as the window server itself has it at this moment.
/// NSWorkspace hears of a change only when this program's run loop runs, so
/// it can be late. None when this macOS does not say.
unsafe fn front_process() -> Option<i32> {
    front_serial().and_then(|serial| pid_of(&serial))
}

/// The same app by its serial number, as the window server wants it named.
unsafe fn front_serial() -> Option<Serial> {
    let ask = std::mem::transmute::<*mut c_void, FrontProcess>(private_function("_SLPSGetFrontProcess")?);
    let mut serial = Serial::default();
    if ask(&mut serial) != 0 { None } else { Some(serial) }
}

/// Whether an app is hidden (Cmd+H). False when this macOS does not say.
unsafe fn is_hidden(serial: &Serial) -> bool {
    let Some(ask) = private_function("IsProcessVisible") else { return false };
    let ask = std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*const Serial) -> u8>(ask);
    ask(serial) == 0
}

/// Put your app in front again, in place of the agent's app `pid`: by the
/// window server, which waits for neither of the two. True when `pid` is no
/// longer the front app.
unsafe fn give_front(yours: &Serial, pid: i32) -> bool {
    let Some(set) = private_function("_SLPSSetFrontProcessWithOptions") else { return false };
    let set = std::mem::transmute::<*mut c_void, SetFrontProcess>(set);
    if set(yours, 0, 0x200) != 0 {
        return false;
    }
    let patience = Instant::now() + Duration::from_millis(50);
    while front_process() == Some(pid) {
        if Instant::now() >= patience {
            return false;
        }
        sleep(0.002);
    }
    true
}

/// The app your keyboard goes to, as the window server itself has it.
/// None when this macOS does not say.
unsafe fn keyboard_process() -> Option<i32> {
    let ask = std::mem::transmute::<*mut c_void, KeyFocusProcess>(private_function("SLPSGetKeyFocusProcess")?);
    let (mut serial, mut connection) = (Serial::default(), 0u32);
    if ask(&mut serial, &mut connection) != 0 { None } else { pid_of(&serial) }
}

/// An app's name as macOS has it, for the reports.
unsafe fn app_name(pid: i32) -> String {
    let app = msg!(Id; class("NSRunningApplication"), "runningApplicationWithProcessIdentifier:", pid => i32);
    if app.is_null() { format!("process {pid}") } else { rust_string(msg!(Id; app, "localizedName")) }
}

/// Where the pointer is, in the points all screens share.
unsafe fn pointer() -> Point {
    let event = CGEventCreate(null_mut());
    if event.is_null() {
        return Point::default();
    }
    let at = CGEventGetLocation(event);
    CFRelease(event);
    at
}

// ---------------------------------------------------------------- the picture

/// One picture, given back to macOS when dropped.
struct Picture(Id);

impl Drop for Picture {
    fn drop(&mut self) {
        unsafe { CGImageRelease(self.0) }
    }
}

impl Picture {
    /// Its size in pixels.
    unsafe fn size(&self) -> (usize, usize) {
        (CGImageGetWidth(self.0), CGImageGetHeight(self.0))
    }
}

/// One picture of a display, as macOS draws it now.
///
/// Two processes of the SAME program file cannot both take pictures. Seen
/// with two runs of this program, on two displays and on one, and with two
/// runs of one Python: the second asks and gets none, after 5 seconds, then
/// the first gets none either, until one of the two has ended. To try again
/// does not help (tried: 4 tries each at uneven times, 8 runs of 8 got no
/// picture), and CGWindowListCreateImage of the display's rectangle did the
/// same. Two different programs do not block each other, and neither do two
/// copies of this program's file, under another name or in another folder
/// (seen: both got their picture). So a second run at the same time needs a
/// copy of the file of its own.
unsafe fn capture(display: u32) -> Res<Picture> {
    if !CGPreflightScreenCaptureAccess() {
        return Err("no picture: Screen Recording is not allowed for the app this runs in \
                    (System Settings > Privacy & Security > Screen & System Audio Recording)".to_string());
    }
    let image = CGDisplayCreateImage(display);
    if image.is_null() { Err("macOS gave no picture of the display".to_string()) } else { Ok(Picture(image)) }
}

/// Save a picture as a PNG file, with macOS's own PNG writer.
unsafe fn save_png(picture: &Picture, path: &Path) -> Res<()> {
    let failed = || format!("could not save {}", path.display());
    let bytes = path.as_os_str().as_encoded_bytes();
    let url = CFURLCreateFromFileSystemRepresentation(null(), bytes.as_ptr(), bytes.len() as isize, 0);
    if url.is_null() {
        return Err(failed());
    }
    let png = cf_string("public.png");
    let file = CGImageDestinationCreateWithURL(url, png, 1, null_mut());
    CFRelease(png);
    CFRelease(url);
    if file.is_null() {
        return Err(failed());
    }
    CGImageDestinationAddImage(file, picture.0, null_mut());
    let saved = CGImageDestinationFinalize(file);
    CFRelease(file);
    if saved { Ok(()) } else { Err(failed()) }
}

// A CGImage never changes once it is made, and macOS lets any thread keep and
// release one. So a Picture can go from the thread that takes it to the window.
unsafe impl Send for Picture {}
unsafe impl Sync for Picture {}

/// A picture's pixels when macOS keeps them the way this program wants them
/// already: four bytes a pixel, in memory blue, green, red, alpha. That is
/// how a picture of a display comes (seen on macOS 27.0: 32 bits a pixel,
/// alpha first and always 255, low byte first). Only the filling at the end
/// of every row is left out: a display 1470 pixels wide has 5888 bytes a
/// row, not 5880. None when the picture is kept another way.
unsafe fn pixels_copied(picture: &Picture) -> Option<Vec<u8>> {
    let (width, height) = picture.size();
    let (info, row) = (CGImageGetBitmapInfo(picture.0), CGImageGetBytesPerRow(picture.0));
    let alpha = info & ALPHA_MASK;
    let as_wanted = CGImageGetBitsPerPixel(picture.0) == 32 && CGImageGetBitsPerComponent(picture.0) == 8
        && info & ORDER_MASK == ORDER_32_LITTLE && info & FLOAT_COMPONENTS == 0
        && [ALPHA_FIRST_PREMULTIPLIED, ALPHA_FIRST, ALPHA_SKIPPED_FIRST].contains(&alpha);
    if !as_wanted || width == 0 || height == 0 || row < width * 4 {
        return None;
    }
    let data = Cf(CGDataProviderCopyData(CGImageGetDataProvider(picture.0)));
    let needed = row * (height - 1) + width * 4; // macOS gives some bytes more, never fewer
    if data.0.is_null() || (CFDataGetLength(data.0) as usize) < needed {
        return None;
    }
    let bytes = std::slice::from_raw_parts(CFDataGetBytePtr(data.0), needed);
    let mut pixels = Vec::with_capacity(width * height * 4);
    for line in bytes.chunks(row) {
        pixels.extend_from_slice(&line[..width * 4]);
    }
    if alpha == ALPHA_SKIPPED_FIRST {
        // the fourth byte means nothing there: make it "solid", so that two pictures compare by their colours
        for pixel in pixels.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
    }
    Some(pixels)
}

/// The same for a picture kept any other way (another byte order, more
/// bits a colour): macOS draws it into bytes laid out as wanted. In the
/// picture's own colours when macOS can draw in those, so that no colour
/// changes, and in plain RGB when not.
unsafe fn pixels_drawn(picture: &Picture) -> Res<Vec<u8>> {
    let (width, height) = picture.size();
    if width == 0 || height == 0 {
        return Err("the picture is empty".to_string());
    }
    let mut pixels = vec![0u8; width * height * 4];
    let plain = Cf(CGColorSpaceCreateDeviceRGB());
    for space in [CGImageGetColorSpace(picture.0), plain.0] {
        if space.is_null() {
            continue;
        }
        let canvas = Cf(CGBitmapContextCreate(pixels.as_mut_ptr() as *mut c_void, width, height, 8, width * 4,
                                              space, BGRA));
        if canvas.0.is_null() {
            continue;
        }
        let all = Rect { origin: Point::default(), size: Size { width: width as f64, height: height as f64 } };
        CGContextDrawImage(canvas.0, all, picture.0);
        return Ok(pixels);
    }
    Err("macOS did not give the picture's pixels".to_string())
}

/// A picture's pixels as bytes: rows from the top down, four bytes a pixel
/// (blue, green, red, alpha) and nothing between the rows. `picture.size()`
/// says how many. For the BMP writer, for the menu bar, and to tell whether two
/// pictures differ: two pictures of a display where nothing moved give the
/// same bytes.
unsafe fn pixels_of(picture: &Picture) -> Res<Vec<u8>> {
    match pixels_copied(picture) {
        Some(pixels) => Ok(pixels),
        None => pixels_drawn(picture),
    }
}

/// Pixels (top-down BGRA) as a picture again: for the viewer and --shot,
/// which show the picture itself. `like` is the picture the pixels came
/// from, for its colours.
unsafe fn picture_from(width: usize, height: usize, bgra: &[u8], like: &Picture) -> Res<Picture> {
    if width == 0 || height == 0 || bgra.len() < width * height * 4 {
        return Err("there are no pixels to make a picture of".to_string());
    }
    // a copy of the pixels, which the picture keeps
    let data = Cf(CFDataCreate(null(), bgra.as_ptr(), (width * height * 4) as isize));
    let provider = Cf(CGDataProviderCreateWithCFData(data.0));
    let plain = Cf(CGColorSpaceCreateDeviceRGB());
    let own = CGImageGetColorSpace(like.0);
    let image = CGImageCreate(width, height, 8, 32, width * 4, if own.is_null() { plain.0 } else { own }, BGRA,
                              provider.0, null(), false, 0);
    if image.is_null() { Err("macOS made no picture of the pixels".to_string()) } else { Ok(Picture(image)) }
}

/// Top-down BGRA pixels as a BMP file, 24 bits a pixel and not packed: the
/// picture a web page takes that costs no time to make.
fn bmp(width: i32, height: i32, bgra: &[u8]) -> Vec<u8> {
    let (w, h) = (width.max(0) as usize, height.max(0) as usize);
    if w == 0 || h == 0 || bgra.len() < w * h * 4 {
        return Vec::new();
    }
    let row = (w * 3 + 3) & !3; // every row is filled up to a multiple of four bytes
    let mut file = Vec::with_capacity(54 + row * h);
    file.extend_from_slice(b"BM");
    file.extend_from_slice(&((54 + row * h) as u32).to_le_bytes());
    file.extend_from_slice(&[0; 4]);
    file.extend_from_slice(&54u32.to_le_bytes()); // where the pixels start
    file.extend_from_slice(&40u32.to_le_bytes());
    file.extend_from_slice(&(w as i32).to_le_bytes());
    file.extend_from_slice(&(h as i32).to_le_bytes()); // rows from the bottom up
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&24u16.to_le_bytes());
    file.extend_from_slice(&[0; 24]);
    for line in bgra.chunks_exact(w * 4).take(h).rev() {
        for pixel in line.chunks_exact(4) {
            file.extend_from_slice(&pixel[..3]);
        }
        file.resize(file.len() + row - w * 3, 0);
    }
    file
}

// ---------------------------------------------------------------- the menu bar

// The Agent screen's own menu bar.
//
// The bar macOS draws on the Agent screen never shows the menus of an app on
// it. It shows those of an app of yours: the one that was in front when the
// display came on (seen: the bar kept that app's menus while other apps of
// yours were in front, and while apps of the agent had their windows on the
// display). The apps of the agent are kept out of the front. So every
// picture this program takes gets the bar the display would have as a Mac
// of its own: the name and the menus of the app whose window is on top of
// it, and Finder's when it shows only its desktop. The rest of the bar
// stays as macOS drew it: the Apple sign on its left, the clock and the
// signs on its right.
//
// How: macOS is asked for the bar's strip of the display without the bar
// (what is below the bar's own window). Where the picture differs from that
// strip the bar has ink, and your app's menus are the ink right of the Apple
// sign, up to the first wide gap. The strip goes over them, and on it the
// titles of the app on the Agent screen, read through Accessibility, are
// written the way macOS writes them, in the ink the Apple sign has: white
// or black, and as strong as the sign is in the picture (seen on the Agent
// screen: the sign and macOS's own titles were both 0.35 of the way from
// the wallpaper to white).
//
// The gap rule has a limit. Two titles are 20 points apart, and the signs
// on the right are about as far apart as that or closer (seen: 7 to 23
// points), so only a wider gap, 30 points, ends your menus. A sign less
// than 30 points after your last title goes with your menus, and so does
// each next one less than 30 points on. When the ink comes near the right
// end of the bar that way (BAR_END), it is the signs': the bar is left as
// macOS drew it.
//
// The numbers are macOS's own, measured on macOS 27.0.1 on the strips it
// keeps of an app's menus once the app was in front (Finder's, TextEdit's
// and a third app's, for a display with one pixel a point): written with
// them in full white ink, every title had the very pixels of macOS's own.
// With two pixels a point they gave the very pixels too, on Finder's strips
// of a Retina screen whose bar is 33 points high and has its line at 21;
// the height of the line was not seen for a bar 30 points high with two
// pixels a point, so BAR_LINE is taken for it. On the display itself macOS
// does not round a title's width up as the strips do, so its own titles
// start a little further left than the written ones, more with each title
// (seen on the Agent screen: the name at 53.3 for 54, the second title at
// 127.2 for 128, the fifth at 260.9 for 264). An app that never was in
// front has no such strip (seen with a Calculator started hidden), so the
// agent's apps have none to take: that is why the titles are written here.

const BAR_HIGH: f64 = 30.0; // points: the bar of a display with no notch. A bar of another height is left as it is.
const BAR_LAYER: i32 = 24; // the layer of the bar's own window (kCGMainMenuWindowLevel)
const BAR_SIGN: (f64, f64) = (20.0, 34.0); // the Apple sign: from this point to this one
const BAR_CLEAR: (f64, f64) = (38.0, 50.0); // between the sign and the name: no ink from this point to this one
const BAR_MENUS: f64 = 44.0; // the menus are right of here
const BAR_NAME: f64 = 54.0; // where the app's name starts, in bold
const BAR_BETWEEN: f64 = 20.0; // from the end of a title, rounded up to a whole point, to the start of the next
const BAR_LINE: f64 = 19.0; // the line the letters stand on, from the top
const BAR_LETTERS: f64 = 13.0; // the size of the letters, in the system font
const BAR_GAP: f64 = 30.0; // this much of the bar with no ink ends your app's menus: two titles are 20 apart
const BAR_NOISE: i32 = 6; // a pixel this near the clean strip has no ink
const BAR_END: f64 = 60.0; // your menus do not come this near the right end of the bar: ink that does is the signs'
const BAR_WAY: f64 = 24.0; // the ink's strength is read where the strip is at least this far from the ink's colour
const BAR_FAINT: f64 = 0.05; // an ink weaker than this is none
// How often it is asked which titles the own bar needs. At the usual pace (FRAME_INTERVAL) that is with
// every picture, so the picture in which another app comes on top has that app's bar. While the pictures
// are watched as a film they come faster than this: there the pictures of up to this long can still have
// the bar of the app before.
const BAR_LOOK: Duration = Duration::from_millis(200);
const BAR_SOON: Duration = Duration::from_millis(100); // two looks at the bar are at least this far apart
const BAR_AGAIN: Duration = Duration::from_secs(2); // after a look that gave no bar, the next one comes this much later
const TITLES_KEPT: Duration = Duration::from_secs(2); // an app's titles are read again this often
const TITLES_WAIT: f32 = 0.25; // seconds an app gets to give all its titles: the pictures wait for it
// An app that did not give them in that time is asked again this much later, and each time it happens
// again this much later still, up to four times this. One that never gave any is most likely still
// starting (seen: asked from its first moment on, a Calculator gave its titles after 0.3 s and a TextEdit
// after 0.6 s, and one or two reads before that ran out of time): its second time comes after a quarter
// of this.
const TITLES_LATE: Duration = Duration::from_secs(2);

/// The app of the agent whose window is on top on the Agent screen. None
/// when it shows no window of one: only its desktop, which is Finder's.
unsafe fn app_on_top(display: u32, windows: &[Window]) -> Option<App> {
    let (bounds, apps) = (CGDisplayBounds(display), started_apps());
    let lent: Vec<Process> = LENT.lock().unwrap().iter().copied().filter(|process| alive(process)).collect();
    windows.iter().filter(|window| window.layer == 0 && real(window) && overlap(&window.frame, &bounds))
        .find_map(|window| apps.iter().find(|app| app.process.pid == window.pid).cloned().or_else(|| {
            // an app of yours lent to the agent (`lend`)
            lent.iter().find(|process| process.pid == window.pid)
                .map(|process| App { process: *process, name: app_name(process.pid), stage: Stage::Shown, back: None, again: 0 })
        }))
}

/// Finder's process. None when it does not run.
unsafe fn finder() -> Option<i32> {
    let id = Cf(cf_string("com.apple.finder"));
    let found = msg!(Id; class("NSRunningApplication"), "runningApplicationsWithBundleIdentifier:", id.0 => Id);
    let first = msg!(Id; found, "firstObject");
    if first.is_null() { None } else { Some(msg!(i32; first, "processIdentifier")) }
}

/// The titles of an app's menus as its menu bar has them, the app's own name
/// first. An app that never was in front gives them too (seen with a
/// Calculator started hidden). An empty list when the app has none to give
/// (it has no menu bar yet, or Accessibility is not allowed). None when it
/// did not give them all within TITLES_WAIT: the app is asked once for its
/// bar, once for the bar's menus and once for each title, and the limit is
/// for all of that, so each question gets the time that is left.
unsafe fn menu_titles(pid: i32) -> Option<Vec<String>> {
    let late = Instant::now() + Duration::from_secs_f32(TITLES_WAIT);
    let left = || late.saturating_duration_since(Instant::now()).as_secs_f32();
    // An element gets the time that is left for its answer. False when under a hundredth of a second is.
    let time_for = |element: Id| {
        let seconds = left();
        if seconds >= 0.01 {
            AXUIElementSetMessagingTimeout(element, seconds);
        }
        seconds >= 0.01
    };
    let app = Cf(AXUIElementCreateApplication(pid));
    if !time_for(app.0) {
        return None;
    }
    let mut titles = Vec::new();
    if let Some(bar) = ax_get(app.0, "AXMenuBar") {
        if !time_for(bar.0) {
            return None;
        }
        // the first is the Apple menu, which macOS draws as its sign
        for menu in ax_list(bar.0, "AXChildren").iter().skip(1) {
            if !time_for(menu.0) {
                return None;
            }
            titles.extend(ax_text(menu.0, "AXTitle").filter(|title| !title.trim().is_empty()));
        }
    }
    // A question that ran into the limit used the time up and gave nothing: the titles are not all there.
    if left() < 0.01 { None } else { Some(titles) }
}

/// Titles written the way macOS writes them into a menu bar, the first one
/// in bold: `wide` by `high` pixels of BGRA, clear where no letter is, and
/// the point the last title ends at. A title that would reach the point
/// `room` is left out, with all after it. `scale` is the pixels a point has.
/// The ink is white or black, at `strength` (1: full).
unsafe fn written(titles: &[String], wide: usize, high: usize, scale: f64, white: bool, strength: f64,
                  room: f64) -> Option<(Vec<u8>, f64)> {
    let mut pixels = vec![0u8; wide * high * 4];
    let plain = Cf(CGColorSpaceCreateDeviceRGB());
    let canvas = Cf(CGBitmapContextCreate(pixels.as_mut_ptr() as *mut c_void, wide, high, 8, wide * 4, plain.0, BGRA));
    let fonts = [Cf(CTFontCreateUIFontForLanguage(BOLD_SYSTEM_FONT, BAR_LETTERS, null_mut())),
                 Cf(CTFontCreateUIFontForLanguage(SYSTEM_FONT, BAR_LETTERS, null_mut()))];
    if canvas.0.is_null() || fonts.iter().any(|font| font.0.is_null()) {
        return None;
    }
    CGContextScaleCTM(canvas.0, scale, scale); // from here on the canvas counts in points, from its bottom up
    let shade = if white { 1.0 } else { 0.0 };
    CGContextSetRGBFillColor(canvas.0, shade, shade, shade, strength);
    let from_canvas = msg!(Id; class("NSNumber"), "numberWithBool:", true => bool);
    let (mut at, mut ends) = (BAR_NAME, BAR_NAME);
    for (n, title) in titles.iter().enumerate() {
        let text = Cf(cf_string(title));
        if text.0.is_null() {
            continue;
        }
        let (keys, values) = ([FONT, COLOUR_OF_CANVAS], [fonts[n.min(1)].0, from_canvas]);
        let how = msg!(Id; class("NSDictionary"), "dictionaryWithObjects:forKeys:count:",
                       values.as_ptr() => *const Id, keys.as_ptr() => *const Id, keys.len() => usize);
        let string = Cf(msg!(Id; msg!(Id; class("NSAttributedString"), "alloc"), "initWithString:attributes:",
                             text.0 => Id, how => Id));
        if string.0.is_null() {
            continue;
        }
        let line = Cf(CTLineCreateWithAttributedString(string.0));
        if line.0.is_null() {
            continue;
        }
        let long = CTLineGetTypographicBounds(line.0, null_mut(), null_mut(), null_mut()).ceil();
        if at + long > room {
            break;
        }
        CGContextSetTextPosition(canvas.0, at, high as f64 / scale - BAR_LINE);
        CTLineDraw(line.0, canvas.0);
        ends = at + long;
        at = ends + BAR_BETWEEN;
    }
    drop(canvas); // it drew into `pixels`
    Some((pixels, ends))
}

/// An app's menu titles, kept between two reads.
struct Kept {
    pid: i32,
    /// As it gave them last. Empty when it never gave any.
    titles: Vec<String>,
    /// When they are read again.
    again: Instant,
    /// How many reads in a row it did not answer in time.
    late: u32,
}

/// What the picture loop keeps about the bar from one picture to the next.
#[derive(Default)]
struct MenuBar {
    /// When the bar was last looked at.
    looked: Option<Instant>,
    /// When it was last asked which titles the display's own bar needs.
    asked: Option<Instant>,
    /// The bar as macOS drew it at the last look: its first `columns`
    /// columns, row after row. A picture with another one gets a new look.
    drawn: Vec<u8>,
    columns: usize,
    /// What goes over the bar in every picture: rows of `wide` BGRA pixels,
    /// from the column `from` on. Empty: nothing does.
    own: Vec<u8>,
    from: usize,
    wide: usize,
    /// The titles the last look asked for: those of them that had room are in `own`.
    shown: Vec<String>,
    /// The titles of each app that was on top (and Finder's).
    titles: Vec<Kept>,
    /// Why the last look gave no bar, and the reasons said so far.
    failed: Option<&'static str>,
    told: Vec<&'static str>,
}

impl MenuBar {
    /// Put the Agent screen's own bar into a picture of it (top-down BGRA
    /// pixels). True when it did.
    ///
    /// A look at the bar costs about 15 ms, nearly all of it macOS's time
    /// for the strip below the bar (seen). So one is taken only when it is
    /// needed: macOS drew the bar anew (another app has it, or what is under
    /// it changed), or the own bar needs other titles, which is asked every
    /// BAR_LOOK and costs about a quarter of a millisecond, and most times
    /// under one when the app's titles are read again (seen). A busy app
    /// holds the picture until it answers, at most for TITLES_WAIT (seen:
    /// one read of Finder's titles took 0.15 s, among three hundred that
    /// took under two milliseconds). In between, the pixels of the last
    /// look go over every picture: under a tenth of a millisecond (seen).
    /// A look that gave no bar is taken again every BAR_AGAIN.
    unsafe fn put(&mut self, display: u32, pixels: &mut [u8], width: usize, height: usize) -> bool {
        let scale = width as f64 / CGDisplayBounds(display).size.width.max(1.0);
        let rows = (BAR_HIGH * scale) as usize;
        if (scale != 1.0 && scale != 2.0) || height < rows || pixels.len() < width * height * 4 {
            return false; // not a picture the numbers were measured for
        }
        let columns = self.columns.min(width);
        let same = self.drawn.len() == rows * columns * 4
            && (0..rows).all(|row| pixels[row * width * 4..][..columns * 4] == self.drawn[row * columns * 4..][..columns * 4]);
        let mut look = self.looked.map_or(true, |at| {
            (!same && at.elapsed() >= BAR_SOON) || (self.own.is_empty() && at.elapsed() >= BAR_AGAIN)
        });
        if !look && self.asked.map_or(true, |at| at.elapsed() >= BAR_LOOK) {
            self.asked = Some(Instant::now());
            look = self.titles_now(display, &windows_on_screen()) != self.shown;
        }
        if look {
            (self.looked, self.asked) = (Some(Instant::now()), Some(Instant::now()));
            let made = self.renew(display, pixels, width, rows, scale);
            // Why there is no own bar is said once, when two looks in a row failed that way: a bar that
            // macOS has not drawn yet is no news. Not eprintln!: with the terminal gone it would end this thread.
            let why = made.as_ref().err().copied().filter(|why| !why.is_empty());
            if let Some(why) = why.filter(|why| self.failed == Some(*why) && !self.told.contains(why)) {
                let _ = writeln!(std::io::stderr(), "the Agent screen's pictures keep the menu bar as macOS draws it: {why}");
                self.told.push(why);
            }
            self.failed = why;
            (self.from, self.wide, self.own) = made.unwrap_or_default();
            // what this look saw of the bar: as far right as the own bar reaches, and at least its left half
            self.columns = (self.from + self.wide).max(width / 2).min(width);
            self.drawn.clear();
            for row in 0..rows {
                self.drawn.extend_from_slice(&pixels[row * width * 4..][..self.columns * 4]);
            }
        }
        if self.own.is_empty() || self.from + self.wide > width || self.own.len() != rows * self.wide * 4 {
            return false;
        }
        for row in 0..rows {
            let over = &self.own[row * self.wide * 4..][..self.wide * 4];
            pixels[(row * width + self.from) * 4..][..self.wide * 4].copy_from_slice(over);
        }
        true
    }

    /// One look at the bar macOS drew into a picture: what has to go over it
    /// (the column it starts at, how many it is wide, and its pixels). When
    /// the display shows no bar the numbers were measured for: why, in words
    /// for the person, or no words when it shows no bar at all.
    unsafe fn renew(&mut self, display: u32, pixels: &[u8], width: usize, rows: usize, scale: f64)
                    -> Result<(usize, usize, Vec<u8>), &'static str> {
        let bounds = CGDisplayBounds(display);
        let windows = windows_on_screen();
        self.shown = self.titles_now(display, &windows);
        let bar = windows.iter().find(|window| {
            window.layer == BAR_LAYER && window.frame.origin == bounds.origin
                && window.frame.size.width == bounds.size.width
        }).ok_or("")?;
        if bar.frame.size.height != BAR_HIGH {
            return Err("its menu bar is not 30 points high");
        }
        // The strip with no bar in it: what is below the bar's window. CGWindowListCreateImage is one of the
        // calls Apple wants replaced: where a later macOS gives nothing, the bar stays as macOS drew it.
        let strip = Rect { origin: bounds.origin, size: Size { width: bounds.size.width, height: BAR_HIGH } };
        let below = CGWindowListCreateImage(strip, BELOW_WINDOW, bar.id, DISPLAYS_PIXELS);
        if below.is_null() {
            return Err("macOS gave no picture of what is below the bar");
        }
        let below = Picture(below);
        if below.size() != (width, rows) {
            return Err("macOS gave no picture of what is below the bar");
        }
        let clean = pixels_of(&below).map_err(|_| "macOS gave no picture of what is below the bar")?;
        // When macOS cannot read the windows it gives a picture that is clear all over (its header says so):
        // that is no strip either. Seen for a real strip: not clear anywhere.
        let clear = [ALPHA_FIRST_PREMULTIPLIED, ALPHA_FIRST].contains(&(CGImageGetBitmapInfo(below.0) & ALPHA_MASK))
            && clean.chunks_exact(4).all(|pixel| pixel[3] == 0);
        if clear {
            return Err("macOS gave no picture of what is below the bar");
        }
        // How far the picture is from the clean strip at a pixel: the bar's ink there.
        let ink = |x: usize, y: usize| {
            let (is, was) = (&pixels[(y * width + x) * 4..][..3], &clean[(y * width + x) * 4..][..3]);
            (0..3).map(|part| (is[part] as i32 - was[part] as i32).abs()).max().unwrap_or(0)
        };
        let inked = |x: usize| (0..rows).any(|y| ink(x, y) > BAR_NOISE);

        // The Apple sign says which ink the bar has, white or black: its most inked pixel went that way.
        let of_sign = || ((BAR_SIGN.0 * scale) as usize..(BAR_SIGN.1 * scale) as usize)
            .flat_map(|x| (0..rows).map(move |y| (x, y)));
        let sign = of_sign().max_by_key(|&(x, y)| ink(x, y)).ok_or("")?;
        if ink(sign.0, sign.1) <= BAR_NOISE {
            return Err(""); // no sign: the display shows no bar now
        }
        if ((BAR_CLEAR.0 * scale) as usize..(BAR_CLEAR.1 * scale) as usize).any(|x| inked(x)) {
            // ink where a bar has none: the bar has a ground, which the strip below is not
            return Err("its menu bar has a ground of its own");
        }
        let (is, was) = (&pixels[(sign.1 * width + sign.0) * 4..][..3], &clean[(sign.1 * width + sign.0) * 4..][..3]);
        let light = |colours: &[u8]| colours.iter().map(|&part| part as i32).sum::<i32>();
        let white = light(is) > light(was);
        // And how strong the ink is: how far a pixel went from the strip's colour to the ink's, on the colour
        // where that way is longest. Where the sign is solid a pixel went the furthest, and that far is the
        // ink's strength (seen on the Agent screen: 0.35, on the sign and on macOS's own titles alike).
        let full = if white { 255.0 } else { 0.0 };
        let went = |(x, y): (usize, usize)| {
            let (is, was) = (&pixels[(y * width + x) * 4..][..3], &clean[(y * width + x) * 4..][..3]);
            let part = (0..3).max_by_key(|&part| (full as i32 - was[part] as i32).abs())?;
            let way = full - was[part] as f64;
            if way.abs() < BAR_WAY { None } else { Some((is[part] as f64 - was[part] as f64) / way) }
        };
        let furthest = of_sign().filter_map(went).fold(0.0, f64::max);
        let solid: Vec<f64> = of_sign().filter_map(went).filter(|far| *far >= furthest - 0.02).collect();
        let strength = (solid.iter().sum::<f64>() / solid.len().max(1) as f64).min(1.0);
        if strength < BAR_FAINT {
            return Err("the ink of its menu bar could not be read");
        }

        // Your app's menus: the ink right of the sign, up to the first gap that no two titles have between them.
        let (start, gap) = ((BAR_MENUS * scale) as usize, (BAR_GAP * scale) as usize);
        let (mut end, mut x) = (start, start);
        while x < width && x < end + gap {
            if inked(x) {
                end = x + 1;
            }
            x += 1;
        }
        if end + (BAR_END * scale) as usize > width {
            // no such gap before the signs on the right: your menus cannot be told from them
            return Err("your app's menus reach the signs on its right");
        }
        // The first ink after them is the first of the signs on the right: the titles stop short of it.
        let room = (x..width).find(|&x| inked(x)).unwrap_or(width) as f64 / scale - BAR_BETWEEN;
        let (letters, ends) = written(&self.shown, width, rows, scale, white, strength, room)
            .ok_or("the letters could not be drawn")?;

        // Over the bar: the clean strip from the start of your menus to the end of yours or of these, whichever
        // is further right (and two points more, for the faint rim of a last letter), and the letters on it.
        let stop = (end.max((ends * scale).ceil() as usize) + (2.0 * scale) as usize).min(width);
        let mut own = Vec::with_capacity(rows * (stop - start) * 4);
        for y in 0..rows {
            for x in start..stop {
                let (under, letter) = (&clean[(y * width + x) * 4..][..3], &letters[(y * width + x) * 4..][..4]);
                let cover = letter[3] as u32; // how much of this pixel a letter covers, of 255
                for part in 0..3 {
                    // the letters' colours are multiplied by their cover already: they go over what is there
                    own.push((letter[part] as u32 + (under[part] as u32 * (255 - cover) + 127) / 255).min(255) as u8);
                }
                own.push(255);
            }
        }
        Ok((start, stop - start, own))
    }

    /// The titles the display's own bar has to show now: those of the app on
    /// top of it, and Finder's when it shows only its desktop.
    unsafe fn titles_now(&mut self, display: u32, windows: &[Window]) -> Vec<String> {
        let (pid, name) = match app_on_top(display, windows) {
            Some(app) => (Some(app.process.pid), app.name),
            None => (finder(), "Finder".to_string()),
        };
        self.titles_of(pid, &name)
    }

    /// An app's menu titles, its name first, read again every TITLES_KEPT.
    /// When it gives none: those it gave before, else its name alone. One
    /// that did not answer in time is asked again later (see TITLES_LATE).
    unsafe fn titles_of(&mut self, pid: Option<i32>, name: &str) -> Vec<String> {
        let Some(pid) = pid else { return vec![name.to_string()] };
        let at = self.titles.iter().position(|kept| kept.pid == pid).unwrap_or_else(|| {
            self.titles.push(Kept { pid, titles: Vec::new(), again: Instant::now(), late: 0 });
            self.titles.len() - 1
        });
        let kept = &mut self.titles[at];
        if Instant::now() >= kept.again {
            match menu_titles(pid) {
                Some(titles) if !titles.is_empty() => {
                    (kept.titles, kept.again, kept.late) = (titles, Instant::now() + TITLES_KEPT, 0);
                }
                // none to give yet, and said at once (seen: 8 ms from an app just started): it is asked
                // again the next time
                Some(_) => kept.late = 0,
                // not in time: the pictures waited for it, so the next time comes later
                None => {
                    kept.late = (kept.late + 1).min(4);
                    let starting = kept.titles.is_empty() && kept.late == 1;
                    kept.again = Instant::now() + if starting { TITLES_LATE / 4 } else { TITLES_LATE * kept.late };
                }
            }
        }
        if kept.titles.is_empty() { vec![name.to_string()] } else { kept.titles.clone() }
    }
}

/// The latest picture of the Agent screen, shared with the viewer.
struct Frames {
    display: u32,
    stop: AtomicBool,
    latest: Mutex<Latest>,
}

#[derive(Default)]
struct Latest {
    /// The picture, with the display's own menu bar: what the viewer's window shows.
    picture: Option<Arc<Picture>>,
    /// The same picture as top-down BGRA bytes, `width` by `height` pixels.
    pixels: Option<Arc<Vec<u8>>>,
    width: usize,
    height: usize,
    /// One more with every picture that differs from the one before it.
    count: u64,
    /// One more with every picture taken, new or not.
    taken: u64,
    /// The pictures asked for (`ASKED`) before the last try began: that try answered them.
    answered: u64,
    /// --serve: the `count` of the last picture sent out.
    sent: u64,
    /// Why the last try gave no picture. None again once one comes.
    error: Option<String>,
}

/// Runs on a thread of its own: one picture of the display every
/// FRAME_INTERVAL for the viewer and --shot. With --serve (`on_ask`) one at
/// the start, then one only when it is asked for (the order `shot`), and
/// every WATCHED_INTERVAL while the pictures are watched as a film
/// (`WATCHED`). A picture that shows the same as the one before is dropped,
/// so `count` goes up only when something on the display changed, or its own
/// menu bar did: each picture gets that bar (`MenuBar`). macOS lets any
/// thread take pictures. The window is the main thread's. Seen on a display
/// of 1470 by 956 pixels: a picture takes about 14 ms, nearly all of it
/// waiting for macOS, and the whole loop uses under 1% of one core, the own
/// bar included (0.55% with nobody watching and nothing moving, 0.4% without
/// the bar). macOS's own checks of each picture cost far more than that
/// (`ASKED`).
unsafe fn capture_loop(frames: &Frames, on_ask: bool) {
    let mut bar = MenuBar::default();
    while !frames.stop.load(Ordering::SeqCst) {
        let asked = *ASKED.lock().unwrap(); // the pictures asked for so far: this one answers them
        let pool = objc_autoreleasePoolPush();
        let taken = capture(frames.display).and_then(|picture| {
            let (mut pixels, (width, height)) = (pixels_of(&picture)?, picture.size());
            let own_bar = bar.put(frames.display, &mut pixels, width, height);
            Ok((pixels, picture, own_bar))
        });
        let before = frames.latest.lock().unwrap().pixels.clone();
        match taken {
            Ok((pixels, picture, own_bar)) => {
                let new = before.map_or(true, |old| *old != pixels); // compared before the lock is taken
                // The viewer and --shot show the picture itself: with the own bar it is made of the pixels
                // again (seen: under a quarter of a millisecond).
                let (width, height) = picture.size();
                let picture = match new && own_bar {
                    true => picture_from(width, height, &pixels, &picture).unwrap_or(picture),
                    false => picture,
                };
                let mut latest = frames.latest.lock().unwrap();
                latest.taken += 1;
                latest.answered = asked;
                latest.error = None;
                if new {
                    (latest.width, latest.height) = picture.size();
                    latest.picture = Some(Arc::new(picture));
                    latest.pixels = Some(Arc::new(pixels));
                    latest.count += 1;
                }
            }
            Err(e) => {
                let mut latest = frames.latest.lock().unwrap();
                (latest.answered, latest.error) = (asked, Some(e));
            }
        }
        objc_autoreleasePoolPop(pool);
        if !on_ask {
            thread::sleep(FRAME_INTERVAL);
        } else if WATCHED.load(Ordering::SeqCst) {
            thread::sleep(WATCHED_INTERVAL);
        } else {
            // Until a picture is asked for, the film is watched or the program ends. The signal
            // that sets WATCHED cannot wake this wait: it looks again every WATCHED_INTERVAL.
            let mut now = ASKED.lock().unwrap();
            while *now == asked && !WATCHED.load(Ordering::SeqCst) && !frames.stop.load(Ordering::SeqCst) {
                now = ASK.wait_timeout(now, WATCHED_INTERVAL).unwrap().0;
            }
        }
    }
}

// ---------------------------------------------------------------- Accessibility

/// One attribute of an element. None when it has none of that name.
unsafe fn ax_get(element: Id, name: &str) -> Option<Cf> {
    let attribute = Cf(cf_string(name));
    let mut value: Id = null_mut();
    if AXUIElementCopyAttributeValue(element, attribute.0, &mut value) != 0 || value.is_null() {
        return None;
    }
    Some(Cf(value))
}

unsafe fn ax_text(element: Id, name: &str) -> Option<String> {
    let value = ax_get(element, name)?;
    if CFGetTypeID(value.0) == CFStringGetTypeID() { Some(rust_string(value.0)) } else { None }
}

/// The elements an attribute lists (AXChildren, AXWindows), each one kept.
unsafe fn ax_list(element: Id, name: &str) -> Vec<Cf> {
    let mut items = Vec::new();
    if let Some(list) = ax_get(element, name) {
        if CFGetTypeID(list.0) == CFArrayGetTypeID() {
            for n in 0..CFArrayGetCount(list.0) {
                items.push(Cf(CFRetain(CFArrayGetValueAtIndex(list.0, n))));
            }
        }
    }
    items
}

/// Where an element is, in the points all screens share.
unsafe fn ax_frame(element: Id) -> Option<Rect> {
    let (place, size) = (ax_get(element, "AXPosition")?, ax_get(element, "AXSize")?);
    as_frame(place.0, size.0) // it looks first whether the app gave values of the right kind
}

/// Set one attribute. Gives back Accessibility's error number, 0 when it took it.
unsafe fn ax_set(element: Id, name: &str, value: Id) -> i32 {
    let attribute = Cf(cf_string(name));
    AXUIElementSetAttributeValue(element, attribute.0, value)
}

/// An app as Accessibility sees it. A call on it gives up after 3 seconds
/// when the app hangs. Its windows and what is in them do not take that
/// time over: left alone, a call on one of them waits 1.5 seconds (seen).
unsafe fn ax_app(pid: i32) -> Cf {
    let app = Cf(AXUIElementCreateApplication(pid));
    AXUIElementSetMessagingTimeout(app.0, 3.0);
    app
}

/// A place and a size of an answer as one rectangle.
unsafe fn as_frame(place: Id, size: Id) -> Option<Rect> {
    let kind = AXValueGetTypeID();
    if place.is_null() || size.is_null() || CFGetTypeID(place) != kind || CFGetTypeID(size) != kind {
        return None;
    }
    let mut frame = Rect::default();
    if AXValueGetValue(place, AX_POINT, &mut frame.origin as *mut Point as *mut c_void) == 0
        || AXValueGetValue(size, AX_SIZE, &mut frame.size as *mut Size as *mut c_void) == 0
    {
        return None;
    }
    Some(frame)
}

// ---------------------------------------------------------------- shot and viewer

/// Your main screen before anything started: the front app and the pointer.
struct Before {
    front: i32,
    front_name: String,
    pointer: Point,
}

unsafe fn take_shot(name: &str, wait: f64, frames: &Frames, before: &Before) -> Res<()> {
    pump(wait); // the apps get to start
    let seen = frames.latest.lock().unwrap().taken;
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let latest = frames.latest.lock().unwrap();
        if latest.taken != seen || latest.error.is_some() || Instant::now() >= deadline {
            break;
        }
        drop(latest);
        thread::sleep(Duration::from_millis(50)); // a picture taken after the wait
    }
    let picture = {
        let latest = frames.latest.lock().unwrap();
        match (&latest.error, &latest.picture) {
            (None, Some(picture)) => picture.clone(),
            (error, _) => return Err(format!("no picture: {}", error.as_deref().unwrap_or("timed out"))),
        }
    };
    let path = picture_path(name)?;
    save_png(&picture, &path)?;
    let (w, h) = picture.size();
    println!("\nScreenshot of the Agent screen: {} ({w}x{h})", path.display());
    report(&window_rows(frames.display), before);
    Ok(())
}

/// One line of the report for a window: whose it is, its title and its place.
fn window_row(owner: &str, title: &str, frame: &Rect) -> String {
    let (size, at) = (frame.size, frame.origin);
    format!("  {owner:<24} {title:<34} {:.0}x{:.0} at {:.0},{:.0}", size.width, size.height, at.x, at.y)
}

/// The windows on show on the display, top first, as macOS's own list has
/// them. A window of an app this program did not start is there under the
/// name of its app only.
unsafe fn window_rows(display: u32) -> Vec<String> {
    let ours: Vec<i32> = started_apps().iter().map(|app| app.process.pid).collect();
    windows_on(display).iter().map(|(window, owner, title)| {
        window_row(owner, if ours.contains(&window.pid) { title } else { "(another app's)" }, &window.frame)
    }).collect()
}

/// What runs on the Agent screen, its RAM, and whether your side changed.
unsafe fn report(windows: &[String], before: &Before) {
    println!("Apps started on it:");
    for app in started_apps() {
        println!("  {:<24} {}", app.name, process_state(&app));
    }
    println!("Windows on it, top first:");
    for window in windows {
        println!("{window}");
    }
    if windows.is_empty() {
        println!("  (none)");
    }
    let rows = app_memory();
    // the 0.0: with no app running the sum of nothing is -0.0 in Rust, and was printed as "-0 MB"
    let mb = rows.iter().map(|(_, mb, _)| mb).sum::<f64>() + 0.0;
    println!("RAM of the apps on it: {mb:.0} MB physical footprint");
    for (name, mb, what) in &rows {
        println!("{}", format!("  {name:<34} {mb:7.1} MB  {what}").trim_end());
    }
    report_your_side(before);
}

/// Your side: your front app, your pointer, and what the watcher saw of the
/// apps on the Agent screen while it ran.
unsafe fn report_your_side(before: &Before) {
    let (front, name) = front_app();
    let front = if front == before.front {
        format!("unchanged ({})", before.front_name)
    } else if started_apps().iter().any(|app| app.process.pid == front) {
        format!("changed from {} to {}, AN APP OF THE AGENT SCREEN", quote(&before.front_name), quote(&name))
    } else {
        format!("changed from {} to {}, neither is an app of the Agent screen", quote(&before.front_name),
                quote(&name))
    };
    let moved = if pointer() == before.pointer { "not moved" } else { "moved (by you?)" };
    println!("Your front app: {front}. Pointer: {moved}.");
    let seen = SEEN.lock().unwrap();
    if seen.is_empty() {
        println!("None of its apps was seen in front or with your keyboard, and none of their windows on your screen.");
    } else {
        println!("SEEN while it ran:");
        for (what, times) in seen.iter() {
            println!("  {what} ({times} times)");
        }
    }
}

/// What the viewer window is made of, for the methods macOS calls. The
/// objects are kept as plain numbers, so that this can be a static.
struct Viewer {
    frames: Arc<Frames>,
    window: usize,
    /// The layer that fills the window and shows the display's picture.
    picture: usize,
    /// The `count` of the picture on show.
    shown: AtomicU64,
    ticks: AtomicU32,
}

static VIEWER: OnceLock<Viewer> = OnceLock::new();

/// Change layers at once. Left alone, Core Animation glides every change of
/// a layer over a quarter of a second.
unsafe fn at_once(change: impl FnOnce()) {
    let transaction = class("CATransaction");
    msg!((); transaction, "begin");
    msg!((); transaction, "setDisableActions:", true => bool);
    change();
    msg!((); transaction, "commit");
}

/// End the window's loop, so that show_viewer comes back to its caller. The
/// loop only looks whether it was stopped after an event, so an empty event
/// follows the stop.
unsafe fn leave() {
    let app = msg!(Id; class("NSApplication"), "sharedApplication");
    msg!((); app, "stop:", null_mut() => Id);
    let nothing = msg!(Id; class("NSEvent"),
                       "otherEventWithType:location:modifierFlags:timestamp:windowNumber:context:subtype:data1:data2:",
                       EVENT_APPLICATION_DEFINED => usize, Point::default() => Point, 0 => usize, 0.0 => f64,
                       0 => isize, null_mut() => Id, 0 => i16, 0 => isize, 0 => isize);
    msg!((); app, "postEvent:atStart:", nothing => Id, true => bool);
}

/// "tick:", from the timer, four times a second on the main thread: show the
/// newest picture when it is another one than the one on show, and every two
/// seconds say in the title how many windows are on the display and how much
/// RAM its apps use. Ctrl+C and "kill" close the window from here.
unsafe extern "C" fn viewer_tick(_this: Id, _method: Id, _timer: Id) {
    let Some(viewer) = VIEWER.get() else { return };
    if INTERRUPTED.load(Ordering::SeqCst) || viewer.frames.stop.load(Ordering::SeqCst) {
        leave();
        return;
    }
    let (count, picture, error) = {
        let latest = viewer.frames.latest.lock().unwrap();
        (latest.count, latest.picture.clone(), latest.error.clone())
    };
    if let (true, Some(picture)) = (count != viewer.shown.load(Ordering::Relaxed), picture) {
        at_once(|| msg!((); viewer.picture as Id, "setContents:", picture.0 => Id)); // the layer keeps the picture
        viewer.shown.store(count, Ordering::Relaxed);
    }
    if viewer.ticks.fetch_add(1, Ordering::Relaxed) % 8 == 0 {
        let title = match error {
            Some(error) => format!("Agent screen - {error}"),
            None => {
                let count = windows_on(viewer.frames.display).len();
                let mb = app_memory().iter().map(|(_, mb, _)| mb).sum::<f64>() + 0.0; // never "-0", see `report`
                format!("Agent screen - {count} window{} on it - its apps use {mb:.0} MB RAM - view only",
                        if count == 1 { "" } else { "s" })
            }
        };
        let title = Cf(cf_string(&title));
        msg!((); viewer.window as Id, "setTitle:", title.0 => Id);
    }
}

/// "windowWillClose:": closing the window ends the viewer.
unsafe extern "C" fn viewer_closed(_this: Id, _method: Id, _note: Id) {
    leave();
}

/// "applicationShouldTerminate:": Cmd+Q, and Quit in the Dock. The answer is
/// "not yet": macOS would end the program on the spot, with no cleanup.
/// The loop is left instead, and the program ends by itself.
unsafe extern "C" fn viewer_quit(_this: Id, _method: Id, _app: Id) -> usize {
    leave();
    TERMINATE_CANCEL
}

/// The object macOS tells what happens to the window and the app: one of a
/// class that is made here, while running, with the three methods above.
unsafe fn viewer_object() -> Res<Id> {
    type Told = unsafe extern "C" fn(Id, Id, Id);
    type Asked = unsafe extern "C" fn(Id, Id, Id) -> usize;
    type Method = unsafe extern "C" fn();
    let mut made = class("AutoCuaViewer");
    if made.is_null() {
        made = objc_allocateClassPair(class("NSObject"), b"AutoCuaViewer\0".as_ptr() as *const c_char, 0);
        if made.is_null() {
            return Err("could not make the viewer window".to_string());
        }
        // the letters say what a method takes and gives: v nothing, Q a number, @ an object, : a method name
        let methods: [(&str, &[u8], Method); 3] = [
            ("tick:", b"v@:@\0", std::mem::transmute::<Told, Method>(viewer_tick)),
            ("windowWillClose:", b"v@:@\0", std::mem::transmute::<Told, Method>(viewer_closed)),
            ("applicationShouldTerminate:", b"Q@:@\0", std::mem::transmute::<Asked, Method>(viewer_quit)),
        ];
        for (name, types, method) in methods {
            class_addMethod(made, selector(name), method, types.as_ptr() as *const c_char);
        }
        objc_registerClassPair(made);
    }
    Ok(msg!(Id; msg!(Id; made, "alloc"), "init"))
}

/// The app's menu: Cmd+M, Cmd+W and Cmd+Q come from it. The menu bar shows
/// it only under the Regular policy. Its keys work under both.
unsafe fn viewer_menu(app: Id) {
    let (bar, top, menu) = (new_object("NSMenu"), new_object("NSMenuItem"), new_object("NSMenu"));
    for (title, action, key) in [("Minimize", "performMiniaturize:", "m"), ("Close Window", "performClose:", "w"),
                                 ("Quit Agent screen", "terminate:", "q")] {
        let (title, key) = (Cf(cf_string(title)), Cf(cf_string(key)));
        let item = msg!(Id; msg!(Id; class("NSMenuItem"), "alloc"), "initWithTitle:action:keyEquivalent:",
                        title.0 => Id, selector(action) => Id, key.0 => Id);
        msg!((); menu, "addItem:", item => Id);
        msg!((); item, "release");
    }
    msg!((); top, "setSubmenu:", menu => Id);
    msg!((); bar, "addItem:", top => Id);
    msg!((); app, "setMainMenu:", bar => Id);
    for made in [menu, top, bar] {
        msg!((); made, "release");
    }
}

/// A window on your main screen that shows the Agent screen live, view
/// only: 60% of the main screen's width, in the display's shape, in the
/// middle. With `back` it opens behind every other window and takes nothing
/// from the app in front: no Dock icon, no menu bar, never active by
/// itself. Without, it opens in front as a program you started yourself,
/// with a Dock icon and a menu.
///
/// Comes back when the window is closed, on Cmd+Q, on Ctrl+C in the
/// terminal, and when `frames.stop` is set. Has to run on the main thread:
/// macOS allows windows nowhere else.
///
/// Seen on macOS 27.0 with `back`: the window is the last of the main
/// screen's windows, macOS never has this program as the active one, and
/// your front app keeps your keyboard. The way in front has not been run yet.
unsafe fn show_viewer(frames: &Arc<Frames>, back: bool) -> Res<()> {
    let failed = || "could not make the viewer window".to_string();
    if VIEWER.get().is_some() {
        return Err("the viewer window was open once already: one a program".to_string());
    }
    let app = msg!(Id; class("NSApplication"), "sharedApplication");
    if app.is_null() {
        return Err(failed());
    }
    msg!(bool; app, "setActivationPolicy:", if back { POLICY_ACCESSORY } else { POLICY_REGULAR } => isize);
    let object = viewer_object()?;
    msg!((); app, "setDelegate:", object => Id);
    viewer_menu(app);

    let shape = CGDisplayBounds(frames.display).size;
    let width = (CGDisplayBounds(CGMainDisplayID()).size.width * 0.6).round();
    let height = (width * shape.height / shape.width.max(1.0)).round();
    let content = Rect { origin: Point::default(), size: Size { width, height } };
    let window = msg!(Id; msg!(Id; class("NSWindow"), "alloc"), "initWithContentRect:styleMask:backing:defer:",
                      content => Rect, WINDOW_STYLE => usize, BUFFERED => usize, false => bool);
    if window.is_null() {
        return Err(failed());
    }
    msg!((); window, "setReleasedWhenClosed:", false => bool); // it is let go at the end of this function
    msg!((); window, "center");
    let title = Cf(cf_string("Agent screen - starting"));
    msg!((); window, "setTitle:", title.0 => Id);
    msg!((); window, "setDelegate:", object => Id);

    // The picture: a layer that fills the window, black where the picture does not reach.
    let picture = new_object("CALayer");
    let black = msg!(Id; class("NSColor"), "blackColor");
    msg!((); picture, "setBackgroundColor:", msg!(Id; black, "CGColor") => Id);
    msg!((); picture, "setContentsGravity:", KEEP_SHAPE => Id);
    msg!((); window, "setBackgroundColor:", black => Id);
    let view = msg!(Id; window, "contentView");
    msg!((); view, "setLayer:", picture => Id); // the layer first, then "wants": AppKit then never draws into it
    msg!((); view, "setWantsLayer:", true => bool);

    let viewer = Viewer {
        frames: frames.clone(),
        window: window as usize,
        picture: picture as usize,
        shown: AtomicU64::new(0),
        ticks: AtomicU32::new(0),
    };
    if VIEWER.set(viewer).is_err() {
        return Err(failed());
    }

    // The timer runs in the common modes, so also while you drag or resize the window.
    let timer = msg!(Id; class("NSTimer"), "timerWithTimeInterval:target:selector:userInfo:repeats:",
                     FRAME_INTERVAL.as_secs_f64() => f64, object => Id, selector("tick:") => Id, null_mut() => Id,
                     true => bool);
    let main_loop = msg!(Id; class("NSRunLoop"), "mainRunLoop");
    msg!((); main_loop, "addTimer:forMode:", timer => Id, RUN_LOOP_COMMON_MODES => Id);

    viewer_tick(object, null_mut(), null_mut()); // the picture and the title, when a picture is there already
    if back {
        msg!((); window, "orderBack:", null_mut() => Id);
    } else {
        msg!((); app, "activateIgnoringOtherApps:", true => bool);
        msg!((); window, "makeKeyAndOrderFront:", null_mut() => Id);
        msg!((); window, "orderFrontRegardless"); // in front also when macOS does not make this program the active one
    }
    msg!((); app, "run"); // until leave()

    msg!((); timer, "invalidate");
    msg!((); window, "setDelegate:", null_mut() => Id);
    msg!((); app, "setDelegate:", null_mut() => Id);
    msg!((); window, "close");
    for made in [picture, window, object] {
        msg!((); made, "release");
    }
    Ok(())
}

// ---------------------------------------------------------------- serving another program

/// One message to the program that reads this one's stdout: a line
/// "<kind> <bytes>", then that many bytes. False when nobody reads any more.
fn send(kind: &str, data: &[u8]) -> bool {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{kind} {}", data.len()).is_ok() && out.write_all(data).is_ok() && out.flush().is_ok()
}

/// The order `shot` of --serve: a picture taken after the order came. Done once
/// the frame loop has taken one and that picture, or a newer one, has gone out
/// as "frame": the answer comes after it, so the other program has it then.
fn shot(frames: &Frames) -> Res<String> {
    let asked = {
        let mut asked = ASKED.lock().unwrap();
        *asked += 1;
        *asked
    };
    ASK.notify_all();
    let (deadline, mut newest) = (Instant::now() + SHOT_WAIT, None);
    loop {
        {
            let latest = frames.latest.lock().unwrap();
            if latest.answered >= asked {
                if let Some(e) = &latest.error {
                    return Err(format!("no picture: {e}"));
                }
                // `count` only goes up: the picture this order's try left, or a newer one
                if latest.sent >= *newest.get_or_insert(latest.count) {
                    return Ok("shot".to_string());
                }
            }
        }
        if Instant::now() >= deadline {
            return Err("no picture came in time".to_string());
        }
        thread::sleep(Duration::from_millis(5));
    }
}

/// The Agent screen for another program, over this program's own pipes.
///
/// Out on stdout, as messages: "place", once at the start, where the display
/// is among the screens ("x y width height", in the points all screens
/// share); "frame", every new picture as a BMP file; "note", words about a
/// picture that could not be taken or an app that could not be started; and
/// "answer", one for every order below, in the order they came: "ok" and
/// what was done, or "error: " and why not.
///
/// In on stdin, one order a line. A line that is no order gets no answer.
///   run <app>            start an app on the Agent screen, by its name or
///                        the path of its .app. Answer: "ok process <pid>".
///   open <field> ...     open files and links with an app on the Agent
///                        screen. Each field is a letter, "=", and its text
///                        in hex, two digits a byte: a the app (its name or
///                        the path of its .app), b the app by its bundle id,
///                        f a file, u a link, w one more word for the app's
///                        start. And t=1 for the app that edits plain text,
///                        n=1 for a new copy. With no app named it is the
///                        one macOS opens the first file or link with. An
///                        app that runs on the Agent screen already takes
///                        them and gets no second copy, unless n=1. Answer:
///                        "ok process <pid> <the app's name>".
///   apps                 the apps started on the Agent screen that still
///                        run. Answer: "ok processes" and their ids.
///   copies <pid>         the copies of an app of the Agent screen (by its
///                        process id) that run and are not the agent's:
///                        yours. Answer: "ok copies" and their ids.
///   groups <file>        the file the shell tool writes the process group of
///                        each of its commands to, its path in hex. What such
///                        a command starts by itself is taken on as an app of
///                        the agent, see `adopt`. Answer: "ok groups".
///   hold                 an app of yours opens a file or a folder for the
///                        agent (its app_exchange take): your windows on the Agent screen
///                        are left there until `lend`, at most HOLD_LIMIT.
///                        Answer: "ok hold".
///   lend                 it has opened: the apps of yours with a window on the
///                        Agent screen now are lent to the agent, in place of
///                        those before (LENT). Answer: "ok lent" and their ids.
///   give_back            every loan ends: the lent windows go back to your
///                        screen, where they were. Answer: "ok given back".
///   send <pid>           an app on the Agent screen goes to your screen with
///                        every window it has here, and is yours until `back`
///                        (`send_away`). Answer: "ok sent" and how many windows;
///                        for an app of yours that was lent, which is lent no
///                        longer, "ok returned" and how many.
///   back <pid>           it comes back, each window where it was
///                        (`come_back`). Answer: "ok back" and how many, or
///                        "ok back gone" when it has ended.
///   take <window id>     a window of an app of yours comes onto the Agent
///                        screen and its app is lent to the agent
///                        (`take_window`). Answer: "ok lent" and the lent apps' ids.
///   shot                 a picture of the Agent screen now: one taken after
///                        the order came goes out as "frame" before the
///                        answer. One that shows the same as the frame before
///                        is not sent again: that frame is it (`shot`).
///                        Answer: "ok shot".
///
/// The pictures have no mouse in them: the other program draws the agent's
/// mouse into what it shows (AutoCua/agent_screen/mac/service.py).
///
/// One picture is taken at the start. After it one only for the order `shot`,
/// and every WATCHED_INTERVAL while the other program shows them as a film:
/// SIGUSR1 says it does, SIGUSR2 that it does not any more (see `watched`).
/// None while nobody needs one (`ASKED`).
///
/// It ends when stdin closes, so when the other program ends, and every app
/// on the Agent screen ends with it.
unsafe fn serve(frames: &Arc<Frames>) -> Res<()> {
    // Before "place" goes out: the other program may send these from then on, and one that
    // nothing here takes would end this program.
    for pace in [SIGUSR1, SIGUSR2] {
        signal(pace, watched as *const () as usize);
    }
    let place = CGDisplayBounds(frames.display);
    let said = format!("{} {} {} {}", place.origin.x, place.origin.y, place.size.width, place.size.height);
    send("place", said.as_bytes());
    let pictures = frames.clone();
    thread::spawn(move || {
        let (mut seen, mut noted) = (0u64, None::<String>);
        loop {
            let (count, pixels, width, height, error) = {
                let latest = pictures.latest.lock().unwrap();
                (latest.count, latest.pixels.clone(), latest.width, latest.height, latest.error.clone())
            };
            // the frame loop keeps trying: each reason is told once
            if error != noted {
                if let Some(e) = &error {
                    send("note", format!("no picture: {e}").as_bytes());
                }
                noted = error;
            }
            // `count` only goes up when the picture changed: one where nothing moved is not sent again
            if let (true, Some(pixels)) = (count != seen, pixels) {
                seen = count;
                if !send("frame", &bmp(width as i32, height as i32, &pixels)) {
                    return;
                }
                pictures.latest.lock().unwrap().sent = count; // the order `shot` waits for this
            }
            thread::sleep(Duration::from_millis(30));
        }
    });
    for line in std::io::stdin().lines() {
        let Ok(line) = line else { break };
        let done = if let Some(app) = line.strip_prefix("run ") {
            match start(frames.display, app.trim(), &[]) {
                Ok(pid) => {
                    eprintln!("started on the Agent screen: {} (process {pid})", app.trim());
                    Ok(format!("process {pid}"))
                }
                Err(e) => {
                    let said = format!("could not start on the Agent screen: {}: {e}", app.trim());
                    send("note", said.as_bytes());
                    Err(said)
                }
            }
        } else if let Some(fields) = line.strip_prefix("open ") {
            match wanted_of(fields).and_then(|wanted| open_wanted(frames.display, &wanted)) {
                Ok((pid, name)) => {
                    eprintln!("opened on the Agent screen: {name} (process {pid})");
                    Ok(format!("process {pid} {name}"))
                }
                Err(e) => {
                    send("note", format!("could not open on the Agent screen: {e}").as_bytes());
                    Err(e)
                }
            }
        } else if let Some(file) = line.strip_prefix("groups ") {
            match unhex(file.trim()).filter(|path| !path.is_empty()) {
                Some(path) => {
                    let mut groups = GROUPS.lock().unwrap();
                    if groups.file.as_deref() != Some(Path::new(&path)) {
                        (groups.file, groups.read) = (Some(PathBuf::from(path)), 0);
                    }
                    Ok("groups".to_string())
                }
                None => Err("the order groups takes the path of a file, written in hex".to_string()),
            }
        } else if let Some(pid) = line.strip_prefix("copies ") {
            match pid.trim().parse::<i32>() {
                Ok(pid) => other_copies(pid).map(|others| {
                    format!("copies {}", others.iter().map(|other| other.to_string()).collect::<Vec<_>>().join(" "))
                }),
                Err(_) => Err("the order copies takes the process id of an app on the Agent screen".to_string()),
            }
        } else if line.trim() == "hold" {
            *HOLD.lock().unwrap() = Some((Instant::now(), windows_on_screen()));
            Ok("hold".to_string())
        } else if line.trim() == "lend" {
            let lent = lend(frames.display);
            Ok(format!("lent {}", lent.iter().map(|pid| pid.to_string()).collect::<Vec<_>>().join(" ")))
        } else if line.trim() == "give_back" {
            *HOLD.lock().unwrap() = None;
            for pid in lent_now() {
                let _ = send_away(frames.display, pid); // checked, and put again when it does not go at once
            }
            LENT.lock().unwrap().clear();
            expect_window(); // the keeper looks every 10 ms for a second: the windows go back at once
            Ok("given back".to_string())
        } else if let Some(pid) = line.strip_prefix("send ") {
            match pid.trim().parse::<i32>() {
                Ok(pid) => send_away(frames.display, pid),
                Err(_) => Err("the order send takes the process id of an app on the Agent screen".to_string()),
            }
        } else if let Some(pid) = line.strip_prefix("back ") {
            match pid.trim().parse::<i32>() {
                Ok(pid) => come_back(frames.display, pid),
                Err(_) => Err("the order back takes the process id of an app that was sent".to_string()),
            }
        } else if let Some(id) = line.strip_prefix("take ") {
            match id.trim().parse::<u32>() {
                Ok(id) => take_window(frames.display, id),
                Err(_) => Err("the order take takes the id of a window on your screen".to_string()),
            }
        } else if line.trim() == "shot" {
            shot(frames)
        } else if line.trim() == "apps" {
            // By id and birth (`alive`): a later process that macOS gave an ended app's id is not one.
            let running: Vec<String> =
                started_apps().iter().filter(|app| alive(&app.process)).map(|app| app.process.pid.to_string()).collect();
            Ok(format!("processes {}", running.join(" ")))
        } else {
            continue;
        };
        let said = match done {
            Ok(what) => format!("ok {what}"),
            Err(why) => format!("error: {why}"),
        };
        if !send("answer", said.as_bytes()) {
            break;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- main

struct Args {
    shot: Option<String>,
    run: Vec<String>,
    wait: f64,
    serve: bool,
    size: Option<(u32, u32)>,
    retina: bool,
    display: Option<u32>,
    back: bool,
}

fn parse_args() -> Res<Args> {
    let mut args = Args {
        shot: None,
        run: Vec::new(),
        wait: 3.0,
        serve: false,
        size: None,
        retina: false,
        display: None,
        back: false,
    };
    let mut rest = std::env::args().skip(1);
    while let Some(arg) = rest.next() {
        // "--name value" and "--name=value" both work
        let (name, mut inline) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name.to_string(), Some(value.to_string())),
            _ => (arg.clone(), None),
        };
        let mut value = || inline.take().or_else(|| rest.next()).ok_or(format!("{name} needs a value"));
        match name.as_str() {
            "--shot" => args.shot = Some(value()?),
            "--run" => args.run.push(value()?),
            "--wait" => args.wait = value()?.parse().map_err(|_| "--wait needs a number of seconds".to_string())?,
            "--size" => {
                let size = value()?;
                let parsed = size.split_once(['x', 'X']).and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
                match parsed {
                    Some((w, h)) if (320..=8192).contains(&w) && (240..=8192).contains(&h) => args.size = Some((w, h)),
                    _ => return Err("--size needs a size like 1920x1080, from 320x240 to 8192x8192".to_string()),
                }
            }
            "--display" => {
                let id = value()?.parse().map_err(|_| "--display needs the number of a display".to_string())?;
                args.display = Some(id);
            }
            "--serve" => args.serve = true,
            "--retina" => args.retina = true,
            "--back" => args.back = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                std::process::exit(0);
            }
            _ => return Err(format!("unknown option: {arg}")),
        }
    }
    // What cannot both be done is refused here, before anything is started.
    let asked = [("--shot", args.shot.is_some()), ("--serve", args.serve)];
    let modes: Vec<&str> = asked.iter().filter(|(_, given)| *given).map(|(name, _)| *name).collect();
    if modes.len() > 1 {
        return Err(format!("{} cannot go together: a run does one of them", modes.join(" and ")));
    }
    if args.display.is_some() && (args.size.is_some() || args.retina) {
        return Err("--size and --retina are for a display this program makes: with --display the display stays \
                    as it is".to_string());
    }
    if let (true, Some(mode)) = (args.back, modes.first()) {
        return Err(format!("--back cannot go with {mode}: there is no live window then"));
    }
    Ok(args)
}

/// Start the apps on the Agent screen and do what was asked there. An app
/// that could not be started is said and counted in `not_started`: the rest
/// is done all the same, and the run then ends with code 1.
unsafe fn go(args: &Args, frames: &Arc<Frames>, before: &Before,
             capture_thread: &mut Option<thread::JoinHandle<()>>, not_started: &mut u32) -> Res<()> {
    let display = frames.display;
    let mut apps: Vec<(String, Vec<String>)> = Vec::new();
    if args.run.is_empty() && !args.serve {
        apps.push(("Calculator".to_string(), Vec::new()));
    } else {
        apps.extend(args.run.iter().map(|app| (app.clone(), Vec::new())));
    }
    for (app, files) in &apps {
        let files: Vec<&str> = files.iter().map(String::as_str).collect();
        let hidden = |pid| started_apps().iter().any(|app| app.process.pid == pid && app.stage == Stage::Hidden);
        let said = match start(display, app, &files) {
            Ok(pid) if hidden(pid) => format!("started, hidden: {app} (process {pid}) has no window yet"),
            Ok(pid) => format!("started on the Agent screen: {app} (process {pid})"),
            Err(e) => {
                *not_started += 1;
                format!("could not start on the Agent screen: {app}: {e}")
            }
        };
        if args.serve {
            eprintln!("{said}"); // stdout carries the pictures then
        } else {
            println!("{said}");
        }
    }

    let pictures = frames.clone();
    let on_ask = args.serve; // the viewer and --shot take pictures all the time
    *capture_thread = Some(thread::spawn(move || unsafe { capture_loop(&pictures, on_ask) }));
    if args.serve {
        return serve(frames);
    }
    if let Some(png) = &args.shot {
        return take_shot(png, args.wait, frames, before);
    }
    println!("The live window opens on your main screen, {}. Closing it, or Ctrl+C here, ends everything on it.",
             if args.back { "behind your other windows" } else { "in front" });
    show_viewer(frames, args.back)
}

unsafe fn run(args: &Args) -> i32 {
    let (front, front_name) = front_app();
    let before = Before { front, front_name, pointer: pointer() };
    // Ctrl+C, "kill" and a closed terminal window (SIGHUP) only raise a flag: the apps are
    // ended before the display goes.
    for stop_on in [SIGHUP, SIGINT, SIGTERM] {
        let was = signal(stop_on, interrupted as *const () as usize);
        if stop_on == SIGHUP && was == IGNORE {
            signal(SIGHUP, IGNORE); // started with nohup: it goes on when its terminal closes
        }
    }
    // The guard comes first: no app is started without it.
    let opened = match start_guard() {
        Ok(()) => open_display(args),
        Err(e) => Err(e),
    };
    let (display, made) = match opened {
        Ok(opened) => opened,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let said = format!("Agent screen: {} (your main screen: {})", place_of(display), place_of(CGMainDisplayID()));
    if args.serve {
        eprintln!("{said}");
    } else {
        println!("{said}");
    }
    watch(display);
    let frames = Arc::new(Frames { display, stop: AtomicBool::new(false), latest: Mutex::new(Latest::default()) });

    let (mut capture_thread, mut not_started) = (None, 0);
    let result = go(args, &frames, &before, &mut capture_thread, &mut not_started);

    // However it went: stop the pictures, end every app on the Agent screen, then let it go.
    frames.stop.store(true, Ordering::SeqCst);
    if let Some(capture) = capture_thread {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !capture.is_finished() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
    }
    give_back_all(display);
    if !end_all() {
        eprintln!("an app on the Agent screen did not end");
    }
    drop(made);
    match result {
        // A run that Ctrl+C or kill stopped ends with 1 in every mode, as the watcher ends it.
        Ok(()) if INTERRUPTED.load(Ordering::SeqCst) => {
            let _ = writeln!(std::io::stderr(), "{STOPPED}: the apps on the Agent screen were ended");
            1
        }
        Ok(()) if not_started > 0 => 1, // said when it happened
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

fn main() {
    // Started a second time by itself: this copy is the guard of the apps.
    if std::env::args().nth(1).as_deref() == Some(GUARD_WORD) {
        guard();
    }
    let args = match parse_args() {
        Ok(args) => args,
        Err(e) => {
            eprintln!("{e}\n\n{USAGE}");
            std::process::exit(2);
        }
    };
    let code = unsafe {
        let pool = objc_autoreleasePoolPush();
        let code = run(&args);
        objc_autoreleasePoolPop(pool);
        code
    };
    std::process::exit(code);
}
