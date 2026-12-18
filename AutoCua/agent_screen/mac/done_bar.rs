//! app_exchange's button on the person's own screen: "Click when done".
//!
//! While an app of the Agent screen is with the person (mac/controller/view.py
//! `_exchange_send`), a small white button stands at the bottom middle of the
//! screen the app is on, just above the Dock and above every window, and a
//! click on it is their Done. It is the Mac's side of push_screen's button on
//! Windows (windows/controller/service.py): the same white, ring, grey words,
//! size and place. It comes and goes at once, with no movement, and it never
//! takes the keyboard or the front from the app they work in: its window is a
//! panel that is clicked without its program becoming the app in front, and
//! the program is in no Dock.
//!
//! A program of its own, as the Agent screen's is (Mac_CUA.rs beside this
//! file): a window needs a main thread that runs a loop, and the app's own
//! process has none in its desktop shell or in a terminal run. Built with
//! rustc alone, no crate, and no part of the app's crate (which is why it
//! lives here and not in the controller's folder: every .rs there counts as
//! a source of the crate, utils/rust.py):
//!
//!     rustc --edition 2021 -O done_bar.rs -o build/done_bar
//!
//! Started by this folder's service.py (`DoneBar`), which builds it when it
//! is missing or older than this file:
//!
//!     done_bar --parent <process id> --at <x>,<y>
//!
//! `--at` is a point of the screen the button is for, as the window list
//! counts (from the main screen's top left, y downwards). The one line it
//! writes is "done", at the click, and then it ends. It ends too when the
//! process that started it is gone, however that went.

use std::ffi::{c_char, c_void, CString};
use std::io::Write;
use std::process::exit;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

const TEXT: &str = "Click when done";
// Windows' button, in points: 40 high, 22 of room at each side of its words, 18 above the Dock, corners of 8
const HIGH: f64 = 40.0;
const ROOM: f64 = 44.0;
const GAP: f64 = 18.0;
const ROUND: f64 = 8.0;
const FONT: f64 = 14.0;
const SEMIBOLD: f64 = 0.3; // NSFontWeightSemibold
// white, a light grey under the pointer, a thin grey ring, grey words: one value each for red, green and blue
const FILL: f64 = 1.0;
const FILL_HOT: f64 = 245.0 / 255.0;
const RING: f64 = 208.0 / 255.0;
const INK: f64 = 124.0 / 255.0;

const POLICY_ACCESSORY: isize = 1; // NSApplicationActivationPolicyAccessory: no Dock icon, no menu bar
const NONACTIVATING_PANEL: usize = 1 << 7; // NSWindowStyleMaskNonactivatingPanel, with no title bar (borderless is 0)
const BUFFERED: usize = 2; // NSBackingStoreBuffered
const LEVEL: isize = 1000; // the screen saver's, as the edge glow (utils/agent_glow.py): above every window
// on every Space, in its place there, not in the windows Cmd+` goes through, over a full screen app too
const COLLECTION: usize = (1 << 0) | (1 << 4) | (1 << 6) | (1 << 8);
const NO_ANIMATION: isize = 2; // NSWindowAnimationBehaviorNone: it comes and goes at once
// NSTrackingMouseEnteredAndExited, whichever app is in front (ActiveAlways), over what shows of the view (InVisibleRect)
const TRACKING: usize = 0x01 | 0x80 | 0x200;
const ANY_EVENT: usize = usize::MAX; // NSEventMaskAny
const LOOK_EVERY: f64 = 1.0; // seconds between two looks for the process that started it

type Id = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy, Default)]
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

#[link(name = "objc")]
extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Id;
    /// Never called as it stands: `msg!` gives it the type of the method first.
    fn objc_msgSend();
    /// Intel only: how a method gives back a struct too big for the registers (a rectangle).
    #[cfg(target_arch = "x86_64")]
    fn objc_msgSend_stret();
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
    fn objc_allocateClassPair(superclass: Id, name: *const c_char, extra_bytes: usize) -> Id;
    fn objc_registerClassPair(class: Id);
    /// `method` is one of the button's methods, as the one type the runtime takes them all in.
    fn class_addMethod(class: Id, name: Id, method: unsafe extern "C" fn(), types: *const c_char) -> bool;
}

#[link(name = "Foundation", kind = "framework")]
extern "C" {
    #[link_name = "NSDefaultRunLoopMode"]
    static DEFAULT_MODE: Id;
}

#[link(name = "AppKit", kind = "framework")]
extern "C" {
    #[link_name = "NSFontAttributeName"]
    static FONT_NAME: Id;
}

// CALayer, CATextLayer and CATransaction live here.
#[link(name = "QuartzCore", kind = "framework")]
extern "C" {
    #[link_name = "kCAAlignmentCenter"]
    static IN_THE_MIDDLE: Id;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGGetDisplaysWithPoint(point: Point, room: u32, displays: *mut u32, count: *mut u32) -> i32;
    fn CGMainDisplayID() -> u32;
    fn CGColorCreateGenericGray(gray: f64, alpha: f64) -> Id;
    fn CGColorRelease(color: Id);
}

extern "C" {
    fn getppid() -> i32;
}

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

/// Text as an NSString, let go by the pool it was made in.
unsafe fn string(text: &str) -> Id {
    let text = CString::new(text).unwrap_or_default();
    msg!(Id; class("NSString"), "stringWithUTF8String:", text.as_ptr() => *const c_char)
}

/// A message that gives back a rectangle. On an Intel Mac a struct that big
/// comes back through a place the caller names (objc_msgSend_stret); on Apple
/// silicon it comes back as any other value.
unsafe fn rect_of(object: Id, name: &str) -> Rect {
    #[cfg(target_arch = "x86_64")]
    {
        let call: unsafe extern "C" fn(*mut Rect, Id, Id) =
            std::mem::transmute(objc_msgSend_stret as unsafe extern "C" fn());
        let mut rect = Rect::default();
        call(&mut rect, object, selector(name));
        rect
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        msg!(Rect; object, name)
    }
}

// The button now: its face (the layer that is painted), how wide it is, and a press that began on it.
static FACE: AtomicUsize = AtomicUsize::new(0);
static WIDE: AtomicU64 = AtomicU64::new(0);
static PRESSED: AtomicBool = AtomicBool::new(false);

/// The face in white, or in the light grey it has under the pointer: at once, with no fade.
unsafe fn paint(hot: bool) {
    let face = FACE.load(Ordering::SeqCst) as Id;
    if face.is_null() {
        return;
    }
    let transaction = class("CATransaction");
    msg!((); transaction, "begin");
    msg!((); transaction, "setDisableActions:", true => bool);
    let fill = CGColorCreateGenericGray(if hot { FILL_HOT } else { FILL }, 1.0);
    msg!((); face, "setBackgroundColor:", fill => Id);
    CGColorRelease(fill);
    msg!((); transaction, "commit");
}

/// "acceptsFirstMouse:": the first click counts. Its program is never the app in front.
unsafe extern "C" fn first_mouse(_this: Id, _method: Id, _event: Id) -> bool {
    true
}

unsafe extern "C" fn mouse_entered(_this: Id, _method: Id, _event: Id) {
    paint(true);
}

unsafe extern "C" fn mouse_exited(_this: Id, _method: Id, _event: Id) {
    paint(false);
}

unsafe extern "C" fn mouse_down(_this: Id, _method: Id, _event: Id) {
    PRESSED.store(true, Ordering::SeqCst);
}

/// The button let go: a click, when it was pressed on the button and let go on it. The window is
/// taken away first, then the line is written, and the program ends with it.
unsafe extern "C" fn mouse_up(this: Id, _method: Id, event: Id) {
    let at = msg!(Point; event, "locationInWindow"); // the view fills the window: one place in both
    let wide = f64::from_bits(WIDE.load(Ordering::SeqCst));
    let inside = at.x >= 0.0 && at.x <= wide && at.y >= 0.0 && at.y <= HIGH;
    if !(PRESSED.swap(false, Ordering::SeqCst) && inside) {
        return;
    }
    let window = msg!(Id; this, "window");
    if !window.is_null() {
        msg!((); window, "orderOut:", null_mut() => Id);
    }
    let mut out = std::io::stdout();
    let _ = out.write_all(b"done\n");
    let _ = out.flush();
    exit(0);
}

/// The button's view: a class made here, while running, an NSView with the five methods above.
unsafe fn face_class() -> Option<Id> {
    type Told = unsafe extern "C" fn(Id, Id, Id);
    type Asked = unsafe extern "C" fn(Id, Id, Id) -> bool;
    type Method = unsafe extern "C" fn();
    let made = objc_allocateClassPair(class("NSView"), b"AutoCuaDoneBar\0".as_ptr() as *const c_char, 0);
    if made.is_null() {
        return None;
    }
    // the letters say what a method takes and gives: v nothing, c yes or no, @ an object, : a method name
    let methods: [(&str, &[u8], Method); 5] = [
        ("acceptsFirstMouse:", b"c@:@\0", std::mem::transmute::<Asked, Method>(first_mouse)),
        ("mouseEntered:", b"v@:@\0", std::mem::transmute::<Told, Method>(mouse_entered)),
        ("mouseExited:", b"v@:@\0", std::mem::transmute::<Told, Method>(mouse_exited)),
        ("mouseDown:", b"v@:@\0", std::mem::transmute::<Told, Method>(mouse_down)),
        ("mouseUp:", b"v@:@\0", std::mem::transmute::<Told, Method>(mouse_up)),
    ];
    for (name, types, method) in methods {
        class_addMethod(made, selector(name), method, types.as_ptr() as *const c_char);
    }
    objc_registerClassPair(made);
    Some(made)
}

/// The screen the point is on: its room without the Dock and the menu bar, as AppKit counts (from
/// the main screen's bottom left, y upwards), and how many pixels it has to a point. The main
/// screen, when the point is on none.
unsafe fn screen_room(at: Point) -> Option<(Rect, f64)> {
    let (mut display, mut count) = (0u32, 0u32);
    if CGGetDisplaysWithPoint(at, 1, &mut display, &mut count) != 0 || count == 0 {
        display = CGMainDisplayID();
    }
    let screens = msg!(Id; class("NSScreen"), "screens");
    let number = string("NSScreenNumber");
    let mut chosen: Id = null_mut();
    for index in 0..msg!(usize; screens, "count") {
        let screen = msg!(Id; screens, "objectAtIndex:", index => usize);
        let its = msg!(Id; msg!(Id; screen, "deviceDescription"), "objectForKey:", number => Id);
        if !its.is_null() && msg!(u32; its, "unsignedIntValue") == display {
            chosen = screen;
            break;
        }
        if index == 0 {
            chosen = screen; // the main screen
        }
    }
    if chosen.is_null() {
        return None;
    }
    Some((rect_of(chosen, "visibleFrame"), msg!(f64; chosen, "backingScaleFactor")))
}

/// The button, on show. Null when macOS did not make it.
unsafe fn make(at: Point) -> Id {
    let Some((room, scale)) = screen_room(at) else { return null_mut() };
    let Some(kind) = face_class() else { return null_mut() };

    let text = string(TEXT);
    let font = msg!(Id; class("NSFont"), "systemFontOfSize:weight:", FONT => f64, SEMIBOLD => f64);
    let in_font = msg!(Id; class("NSDictionary"), "dictionaryWithObject:forKey:", font => Id, FONT_NAME => Id);
    let words = msg!(Id; msg!(Id; class("NSAttributedString"), "alloc"), "initWithString:attributes:",
                     text => Id, in_font => Id);
    let size = msg!(Size; words, "size");
    msg!((); words, "release");
    let wide = size.width.ceil() + ROOM;
    WIDE.store(wide.to_bits(), Ordering::SeqCst);

    let place = Rect {
        origin: Point { x: (room.origin.x + (room.size.width - wide) / 2.0).round(), y: room.origin.y + GAP },
        size: Size { width: wide, height: HIGH },
    };
    let panel = msg!(Id; msg!(Id; class("NSPanel"), "alloc"), "initWithContentRect:styleMask:backing:defer:",
                     place => Rect, NONACTIVATING_PANEL => usize, BUFFERED => usize, false => bool);
    if panel.is_null() {
        return null_mut();
    }
    msg!((); panel, "setReleasedWhenClosed:", false => bool);
    msg!((); panel, "setOpaque:", false => bool);
    msg!((); panel, "setBackgroundColor:", msg!(Id; class("NSColor"), "clearColor") => Id);
    msg!((); panel, "setHasShadow:", true => bool); // the soft shade round Windows' button
    msg!((); panel, "setLevel:", LEVEL => isize);
    msg!((); panel, "setCollectionBehavior:", COLLECTION => usize);
    msg!((); panel, "setHidesOnDeactivate:", false => bool); // its program is never the app in front
    msg!((); panel, "setAnimationBehavior:", NO_ANIMATION => isize);

    let inside = Rect { origin: Point::default(), size: place.size };
    let view = msg!(Id; msg!(Id; kind, "alloc"), "initWithFrame:", inside => Rect);
    msg!((); view, "setWantsLayer:", true => bool);
    let face = msg!(Id; view, "layer");
    let (ring, ink) = (CGColorCreateGenericGray(RING, 1.0), CGColorCreateGenericGray(INK, 1.0));
    msg!((); face, "setCornerRadius:", ROUND => f64);
    msg!((); face, "setBorderWidth:", 1.0 => f64);
    msg!((); face, "setBorderColor:", ring => Id);
    FACE.store(face as usize, Ordering::SeqCst);
    paint(false);

    // The words: a layer of text in the face's middle, as sharp as the screen is.
    let label = msg!(Id; class("CATextLayer"), "layer");
    let high = size.height.ceil();
    msg!((); label, "setString:", text => Id);
    msg!((); label, "setFont:", font => Id);
    msg!((); label, "setFontSize:", FONT => f64);
    msg!((); label, "setForegroundColor:", ink => Id);
    msg!((); label, "setAlignmentMode:", IN_THE_MIDDLE => Id);
    msg!((); label, "setContentsScale:", scale => f64);
    msg!((); label, "setFrame:", Rect { origin: Point { x: 0.0, y: ((HIGH - high) / 2.0).round() },
                                        size: Size { width: wide, height: high } } => Rect);
    msg!((); face, "addSublayer:", label => Id);
    CGColorRelease(ring);
    CGColorRelease(ink);

    // The pointer coming and going is told to the view, wherever it is and whichever app is in front.
    let area = msg!(Id; msg!(Id; class("NSTrackingArea"), "alloc"), "initWithRect:options:owner:userInfo:",
                    Rect::default() => Rect, TRACKING => usize, view => Id, null_mut() => Id);
    msg!((); view, "addTrackingArea:", area => Id);

    msg!((); panel, "setContentView:", view => Id);
    msg!((); panel, "orderFrontRegardless");
    panel
}

fn main() {
    let (mut parent, mut at) = (0i32, Point::default());
    let mut words = std::env::args().skip(1);
    while let Some(word) = words.next() {
        match word.as_str() {
            "--parent" => parent = words.next().and_then(|n| n.parse().ok()).unwrap_or(0),
            "--at" => {
                let given = words.next().unwrap_or_default();
                let mut parts = given.split(',').map(|n| n.trim().parse::<f64>().unwrap_or(0.0));
                at = Point { x: parts.next().unwrap_or(0.0), y: parts.next().unwrap_or(0.0) };
            }
            _ => {
                eprintln!("usage: done_bar --parent <process id> --at <x>,<y>");
                exit(2);
            }
        }
    }
    unsafe {
        let pool = objc_autoreleasePoolPush();
        let app = msg!(Id; class("NSApplication"), "sharedApplication");
        if app.is_null() {
            exit(1);
        }
        // Not in the Dock, and never the app in front: its one window takes a click without that.
        msg!(bool; app, "setActivationPolicy:", POLICY_ACCESSORY => isize);
        if make(at).is_null() {
            eprintln!("the button could not be made");
            exit(1);
        }
        objc_autoreleasePoolPop(pool);

        // The loop that hands clicks to the window. Not NSApplication's own `run`: that finishes
        // launching the program first, and a launched one takes the front. Each round ends after
        // LOOK_EVERY seconds at the latest, to look for the process that started this one.
        loop {
            let pool = objc_autoreleasePoolPush();
            let until = msg!(Id; class("NSDate"), "dateWithTimeIntervalSinceNow:", LOOK_EVERY => f64);
            let event = msg!(Id; app, "nextEventMatchingMask:untilDate:inMode:dequeue:",
                             ANY_EVENT => usize, until => Id, DEFAULT_MODE => Id, true => bool);
            if !event.is_null() {
                msg!((); app, "sendEvent:", event => Id);
            }
            objc_autoreleasePoolPop(pool);
            if parent > 0 && getppid() != parent {
                exit(0); // the run is gone, however it went
            }
        }
    }
}
