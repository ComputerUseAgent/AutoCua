//! drag: the mouse events of a drag on the Mac's Agent screen, for drag_drop
//! and ground_drag (_drag_on_agent_screen in mac/controller/service.py calls
//! it). The left button goes down at one point, moves to another and comes up
//! there. The events go to one window, by its process id: your own mouse sends
//! none of them, and your pointer does not move.
//!
//! A web page asks at each move whether the button is still held. Its sliders,
//! maps and drag kits let go at the first move that says no. The browser does
//! not take the answer from the event, it asks macOS (NSEvent's
//! pressedMouseButtons), and macOS knows only the real mouse: an event handed
//! to one app does not count. So the button is held for macOS too while the
//! app takes the moves (`Unseen`): 0.04 seconds for the first two, 0.01 for
//! the last. It is a press outside every screen, which moves no pointer and is
//! for no window, and it is taken out again before an app gets it. Measured
//! 2026-12-29 in Brave: without it 5 of 6 kinds of slider stopped at the first
//! move, with it 252 of 252 drags ended where they should.
//!
//! macOS's own frameworks are loaded when a drag is made, and their functions
//! are found by name then, as screenshot.rs does.

use std::cell::Cell;
use std::ffi::{c_char, c_void};
use std::mem::transmute;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering::SeqCst};
use std::sync::{mpsc, Arc};
use std::thread::{self, sleep, JoinHandle};
use std::time::{Duration, Instant};

use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::*;

type Id = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
struct Point {
    x: f64,
    y: f64,
}

/// kCGEventLeftMouseDown, LeftMouseUp and LeftMouseDragged, and the two kinds
/// that say macOS has switched a tap off.
const DOWN: u32 = 1;
const UP: u32 = 2;
const DRAGGED: u32 = 6;
const TAP_OFF: [u32; 2] = [0xFFFF_FFFE, 0xFFFF_FFFF];
/// Fields of an event: how many clicks, which button, the process that sent
/// it, and the window it is for (that one is not in Apple's headers).
const CLICKS: u32 = 1;
const BUTTON: u32 = 3;
const SENDER: u32 = 41;
const WINDOW: u32 = 51;
/// Where the unseen press is: outside every screen, so there is no window.
const NOWHERE: Point = Point { x: -30000.0, y: -30000.0 };

/// The button is down this long before the mouse sets off, as a real one is.
const PRESSED: Duration = Duration::from_millis(50);
/// From one move to the next: an app gets one for each picture of the screen
/// (17 ms), and a sooner one with the next picture.
const APART: Duration = Duration::from_millis(17);
/// The first move is a small one, in points, as a real mouse makes it: some
/// drag kits and carousels count the way from the first move they hear.
const FIRST: f64 = 10.0;
/// How long the button stays held for macOS after a move, for the app to take
/// it. None was in the page later than 17 ms, nearly all within 10 (measured
/// 2026-12-29, 550 moves, also in a browser that was just starting). The last
/// move is one more at the same place, so it may be missed.
const TAKEN: Duration = Duration::from_millis(20);
const LAST_TAKEN: Duration = Duration::from_millis(10);
/// The rest before the last move, which is for a page that was still starting
/// its drag, and the rest after it: a map that is let go sooner glides on.
const SETTLED: Duration = Duration::from_millis(100);
const STILL: Duration = Duration::from_millis(70);
/// From switching the tap off to closing it.
const CLOSING: Duration = Duration::from_millis(10);
/// A drag and drop has begun: it goes the way once more, in so many steps.
const DROP_STEPS: u32 = 12;
const DROP_STEP: Duration = Duration::from_millis(18);

const RTLD_LAZY: i32 = 1;
/// dlsym's "look in everything that is loaded" (macOS's RTLD_DEFAULT).
const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
const UTF8: u32 = 0x0800_0100;
/// QOS_CLASS_USER_INTERACTIVE: as quick as your pointer, also on a busy Mac.
const QUICK: u32 = 0x21;

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFRunLoopCommonModes: Id;
    fn CFRetain(object: Id) -> Id;
    fn CFRelease(object: *const c_void);
    fn CFStringCreateWithCString(allocator: *const c_void, text: *const c_char, encoding: u32) -> *const c_void;
    fn CFMachPortCreateRunLoopSource(allocator: Id, port: Id, order: isize) -> Id;
    fn CFMachPortInvalidate(port: Id);
    fn CFRunLoopGetCurrent() -> Id;
    fn CFRunLoopAddSource(run_loop: Id, source: Id, mode: Id);
    fn CFRunLoopRun();
    fn CFRunLoopStop(run_loop: Id);
}

#[link(name = "objc")]
extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> *const c_void;
    fn objc_msgSend();
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
}

extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
}

/// A text for C, ended by a zero.
macro_rules! text {
    ($text:literal) => {
        concat!($text, "\0").as_ptr().cast::<c_char>()
    };
}

/// A function of macOS by its name, as the kind it is.
macro_rules! named {
    ($name:literal) => {{
        let found = dlsym(RTLD_DEFAULT, text!($name));
        if found.is_null() {
            return Err(format!("this macOS has no {}", $name));
        }
        transmute(found)
    }};
}

type Passing = unsafe extern "C" fn(*mut c_void, u32, Id, *mut c_void) -> Id;

/// macOS's mouse functions, found by name once the frameworks are loaded.
#[derive(Clone, Copy)]
struct Mac {
    sender: unsafe extern "C" fn(i32) -> Id,
    event: unsafe extern "C" fn(Id, u32, Point, u32) -> Id,
    set: unsafe extern "C" fn(Id, u32, i64),
    get: unsafe extern "C" fn(Id, u32) -> i64,
    place: unsafe extern "C" fn(Id) -> Point,
    inside: unsafe extern "C" fn(Id, Point),
    flags: unsafe extern "C" fn(Id, u64),
    post_to: unsafe extern "C" fn(i32, Id),
    press: unsafe extern "C" fn(Point, u32, u32, u32, ...) -> i32,
    tap: unsafe extern "C" fn(u32, u32, u32, u64, Passing, *mut c_void) -> Id,
    tap_on: unsafe extern "C" fn(Id, bool),
    app: unsafe extern "C" fn(i32) -> Id,
    patience: unsafe extern "C" fn(Id, f32) -> i32,
    ask: unsafe extern "C" fn(Id, Id, *mut Id) -> i32,
}

impl Mac {
    unsafe fn load() -> Result<Mac, String> {
        for framework in [text!("/System/Library/Frameworks/ApplicationServices.framework/ApplicationServices"),
                          text!("/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight"),
                          text!("/System/Library/Frameworks/AppKit.framework/AppKit")] {
            dlopen(framework, RTLD_LAZY);
        }
        Ok(Mac {
            sender: named!("CGEventSourceCreate"),
            event: named!("CGEventCreateMouseEvent"),
            set: named!("CGEventSetIntegerValueField"),
            get: named!("CGEventGetIntegerValueField"),
            place: named!("CGEventGetLocation"),
            inside: named!("CGEventSetWindowLocation"),
            flags: named!("CGEventSetFlags"),
            post_to: named!("CGEventPostToPid"),
            // An old call, and the only one that can leave the pointer where it is.
            press: named!("CGPostMouseEvent"),
            tap: named!("CGEventTapCreate"),
            tap_on: named!("CGEventTapEnable"),
            app: named!("AXUIElementCreateApplication"),
            patience: named!("AXUIElementSetMessagingTimeout"),
            ask: named!("AXUIElementCopyAttributeValue"),
        })
    }
}

/// Whether the left button is held, as macOS tells every app that asks.
fn held() -> bool {
    unsafe {
        let ask: unsafe extern "C" fn(Id, *const c_void) -> usize = transmute(objc_msgSend as unsafe extern "C" fn());
        ask(objc_getClass(text!("NSEvent")), sel_registerName(text!("pressedMouseButtons"))) & 1 == 1
    }
}

/// How often something was put on macOS's drag pasteboard: once more each time
/// a drag and drop begins, in any app.
fn drops_begun() -> isize {
    unsafe {
        let pool = objc_autoreleasePoolPush();
        let name = CFStringCreateWithCString(null_mut(), text!("Apple CFPasteboard drag"), UTF8) as Id;
        let board: unsafe extern "C" fn(Id, *const c_void, Id) -> Id = transmute(objc_msgSend as unsafe extern "C" fn());
        let count: unsafe extern "C" fn(Id, *const c_void) -> isize = transmute(objc_msgSend as unsafe extern "C" fn());
        let board = board(objc_getClass(text!("NSPasteboard")), sel_registerName(text!("pasteboardWithName:")), name);
        let begun = count(board, sel_registerName(text!("changeCount")));
        CFRelease(name);
        objc_autoreleasePoolPop(pool);
        begun
    }
}

/// Wait until it is so, 20 ms at most.
fn until(so: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_millis(20);
    while !so() && Instant::now() < end {
        sleep(Duration::from_micros(50));
    }
}

// ---------------------------------------------------------------- the press no app gets

/// What the drag and the tap's thread share.
struct Shared {
    mac: Mac,
    tap: AtomicPtr<c_void>,
    yours: AtomicBool,     // you pressed your own button while ours was held
    taken_out: AtomicU32,  // presses and releases of ours that no app got
    ending: AtomicBool,    // the tap is switched off for good
}

/// The button held for macOS, by a press no app gets: a tap at the last point
/// before a window takes it out.
struct Unseen {
    shared: Arc<Shared>,
    made: Cell<u32>,
    run_loop: Id,
    thread: Option<JoinHandle<()>>,
}

/// A pointer another thread may use.
struct Handed(Id);
unsafe impl Send for Handed {}

/// What macOS calls with each press and release of the left button.
unsafe extern "C" fn passing(_: *mut c_void, kind: u32, event: Id, shared: *mut c_void) -> Id {
    let shared = &*(shared as *const Shared);
    let mac = &shared.mac;
    if TAP_OFF.contains(&kind) {
        if !shared.ending.load(SeqCst) {
            (mac.tap_on)(shared.tap.load(SeqCst), true); // macOS switched it off: on again
        }
    } else if (mac.place)(event) == NOWHERE {
        shared.taken_out.fetch_add(1, SeqCst);
        return null_mut();
    } else if kind == DOWN && (mac.get)(event, SENDER) != std::process::id() as i64 {
        shared.yours.store(true, SeqCst);
    }
    event
}

impl Unseen {
    /// None when macOS gives no tap: then no press is made, and the drag goes without.
    fn ready(mac: Mac) -> Option<Unseen> {
        let shared = Arc::new(Shared { mac, tap: AtomicPtr::new(null_mut()), yours: AtomicBool::new(false),
                                       taken_out: AtomicU32::new(0), ending: AtomicBool::new(false) });
        let (tell, told) = mpsc::channel();
        let seen = shared.clone();
        let thread = thread::spawn(move || unsafe {
            pthread_set_qos_class_self_np(QUICK, 0);
            let kinds = 1u64 << DOWN | 1 << UP; // not the moves: they would come later, through here
            // kCGAnnotatedSessionEventTap, kCGHeadInsertEventTap, kCGEventTapOptionDefault
            let tap = (seen.mac.tap)(2, 0, 0, kinds, passing, Arc::as_ptr(&seen) as *mut c_void);
            if tap.is_null() {
                return;
            }
            seen.tap.store(tap, SeqCst);
            let source = CFMachPortCreateRunLoopSource(null_mut(), tap, 0);
            let run_loop = CFRunLoopGetCurrent();
            CFRunLoopAddSource(run_loop, source, kCFRunLoopCommonModes);
            (seen.mac.tap_on)(tap, true);
            if tell.send(Handed(CFRetain(run_loop))).is_ok() {
                CFRunLoopRun();
            }
            CFMachPortInvalidate(tap);
            CFRelease(source);
            CFRelease(tap);
        });
        let Handed(run_loop) = told.recv_timeout(Duration::from_millis(500)).ok()?;
        Some(Unseen { shared, made: Cell::new(0), run_loop, thread: Some(thread) })
    }

    fn post(&self, down: bool) {
        // 0: the pointer stays where it is. 1: one button.
        unsafe { (self.shared.mac.press)(NOWHERE, 0, 1, down as u32) };
        self.made.set(self.made.get() + 1);
    }

    /// Hold the button for macOS. False when you hold your own: macOS says "held" already.
    fn press(&self) -> bool {
        self.shared.yours.store(false, SeqCst);
        if held() {
            return false;
        }
        self.post(true);
        until(held);
        true
    }

    /// Let it go. Not when you pressed your own button meanwhile: that one is yours to let go.
    fn release(&self) {
        if !self.shared.yours.load(SeqCst) {
            self.post(false);
            until(|| !held());
        }
    }
}

impl Drop for Unseen {
    /// Switched off first and closed a moment later: an event still on its way
    /// through a tap that closes is lost, and it could be a click of yours.
    fn drop(&mut self) {
        until(|| self.shared.taken_out.load(SeqCst) >= self.made.get());
        self.shared.ending.store(true, SeqCst);
        unsafe { (self.shared.mac.tap_on)(self.shared.tap.load(SeqCst), false) };
        sleep(CLOSING);
        unsafe { CFRunLoopStop(self.run_loop) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        unsafe { CFRelease(self.run_loop) };
    }
}

// ---------------------------------------------------------------- the drag

/// One drag: the window it is in, and from where to where. All its events have
/// one sender: a drag and drop asks macOS whether that one holds the button.
struct Drag {
    mac: Mac,
    pid: i32,
    window: i64,
    corner: Point,
    from: Point,
    to: Point,
    sender: Id,
    app: Id,
}

unsafe impl Send for Drag {}
unsafe impl Sync for Drag {}

impl Drag {
    /// Hand one event to the app, `part` of the way (0 to 1) from the first point to the second.
    fn send(&self, kind: u32, part: f64) {
        let Drag { mac, from, to, corner, .. } = self;
        let at = Point { x: from.x + (to.x - from.x) * part, y: from.y + (to.y - from.y) * part };
        unsafe {
            let event = (mac.event)(self.sender, kind, at, 0);
            (mac.set)(event, CLICKS, 1);
            (mac.set)(event, BUTTON, 0);
            (mac.set)(event, WINDOW, self.window);
            (mac.inside)(event, Point { x: at.x - corner.x, y: at.y - corner.y });
            (mac.flags)(event, 0); // no modifier key held
            (mac.post_to)(self.pid, event);
            CFRelease(event);
        }
    }

    /// Wait until the app has time: it has answered a question. A tenth of a second at most.
    fn answered(&self) {
        unsafe {
            let (role, mut answer) = (CFStringCreateWithCString(null_mut(), text!("AXRole"), UTF8), null_mut());
            (self.mac.ask)(self.app, role as Id, &mut answer);
            if !answer.is_null() {
                CFRelease(answer);
            }
            CFRelease(role);
        }
    }

    /// Moves, with the button held for macOS until the app has taken them.
    fn send_held(&self, unseen: Option<&Unseen>, parts: &[f64], taken: Duration) {
        let holds = unseen.filter(|unseen| unseen.press());
        for (nth, part) in parts.iter().enumerate() {
            if nth > 0 {
                sleep(APART);
            }
            self.send(DRAGGED, *part);
        }
        sleep(taken);
        self.answered(); // a busy app takes it after this answer,
        self.answered(); // and before the next
        if let Some(unseen) = holds {
            unseen.release();
        }
    }

    /// From the first point to the second, and let go there.
    fn go(&self) {
        let unseen = Unseen::ready(self.mac);
        let before = drops_begun();
        let begins = |rest: Duration| {
            let end = Instant::now() + rest;
            loop {
                if drops_begun() != before {
                    return true;
                }
                if Instant::now() >= end {
                    return false;
                }
                sleep(Duration::from_millis(4));
            }
        };
        let far = (self.to.x - self.from.x).hypot(self.to.y - self.from.y).max(1.0);
        self.send_held(unseen.as_ref(), &[(FIRST / far).min(0.5), 1.0], TAKEN);
        let drops = begins(SETTLED) || {
            self.send_held(unseen.as_ref(), &[1.0], LAST_TAKEN);
            begins(STILL)
        };
        if drops {
            // A thing is being carried, to be dropped: what lies on its way hears it pass, slower towards the end.
            for step in 1..=DROP_STEPS {
                self.send(DRAGGED, 1.0 - (1.0 - f64::from(step) / f64::from(DROP_STEPS)).powi(3));
                sleep(DROP_STEP);
            }
        }
        self.send(UP, 1.0);
    }
}

impl Drop for Drag {
    fn drop(&mut self) {
        unsafe {
            CFRelease(self.app);
            CFRelease(self.sender);
        }
    }
}

/// Drag in the window `window` of the app `pid`, whose top left corner is
/// `corner`, from the point `start` to `end` (all points as every screen
/// shares them). `sets_off` is called when the mouse leaves the first point:
/// the agent's mouse, which is only drawn, goes along. Raises RuntimeError
/// when macOS makes no mouse event.
#[pyfunction]
fn agent_screen_drag(py: Python<'_>, pid: i32, window: i64, corner: (f64, f64), start: (f64, f64), end: (f64, f64),
                     sets_off: &Bound<'_, PyAny>) -> PyResult<()> {
    let point = |(x, y): (f64, f64)| Point { x, y };
    let mac = unsafe { Mac::load() }.map_err(PyRuntimeError::new_err)?;
    let (sender, app) = unsafe { ((mac.sender)(-1), (mac.app)(pid)) }; // -1: kCGEventSourceStatePrivate
    if sender.is_null() || app.is_null() {
        return Err(PyRuntimeError::new_err("macOS made no mouse event"));
    }
    unsafe { (mac.patience)(app, 0.1) };
    let drag = Drag { mac, pid, window, corner: point(corner), from: point(start), to: point(end), sender, app };
    py.detach(|| {
        drag.send(DOWN, 0.0);
        sleep(PRESSED);
    });
    let told = sets_off.call0();
    py.detach(|| drag.go()); // whatever it said: a button that is down comes up again
    told.map(|_| ())
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(agent_screen_drag, m)?)
}
