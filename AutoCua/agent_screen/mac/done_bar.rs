//! app_exchange's button on the person's own screen: "Click when done".
//!
//! While an app of the Agent screen is with the person (mac/controller/view.py
//! `_exchange_send`), a small white button stands at the bottom middle of the
//! screen the app is on, just above the Dock and above every window, and a
//! click on it is their Done. It is the Mac's side of push_screen's button on
//! Windows (windows/controller/service.py): the same white, ring, grey words,
//! size and place, and the same lines, which take turns on it. The button comes
//! and goes at once; only its words move, for a moment, when the next line
//! comes. It never takes the keyboard or the front from the app they work in:
//! its window is a panel that is clicked without its program becoming the app
//! in front, and the program is in no Dock.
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
//!     done_bar --parent <process id> --at <x>,<y> --app <name>
//!
//! `--at` is a point of the screen the button is for, as the window list
//! counts (from the main screen's top left, y downwards). `--app` is the app
//! that is with them, for the button's first line. The one line it
//! writes is "done", at the click, and then it ends. It ends too when the
//! process that started it is gone, however that went.

use std::ffi::{c_char, c_void, CString};
use std::io::Write;
use std::process::exit;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

// The button's words, as on Windows: first which app is on their screen, then the way back, and after that a
// witty line of the agent's, in an order of each visit's own, with the way back again after every three of
// them. A line stays LINE_TIME seconds, then the next comes up from below while it leaves upward (SLIDE_TIME
// seconds, over RISE of the button's height, slowly at both ends).
// The witty lines are short, so that the button stays small: it is as wide as its longest line needs.
const WAY_BACK: &str = "Click when done";
const LINE_TIME: f64 = 4.0;
const SLIDE_TIME: f64 = 0.7;
const RISE: f64 = 0.55;
const WIT: &[&str] = &[
    "You are the boss", "I serve you, sir", "When will you give it back to me?", "Click me when you are done",
    "One click and I am back at work", "Done? Click me. I'm ready.", "Finished? Give me a click.",
    "I'm the way back. Click me.", "Click me and I take it from here", "Your exit is this button",
    "Tap out here when you are done", "Click = I get my job back", "Hand it back with one click",
    "Miss your own screen? Click.", "This button takes you home", "Click me. I promise to behave.",
    "All done? I'm one click away.", "Press me when the deed is done", "Click and the robot resumes",
    "Your screen is one click away", "Click to return my keyboard", "Click me, I'll take the wheel",
    "Ready when you are. Click.", "Wrap it up, then click me", "Click to release the human",
    "End of your shift? Click here.", "Click here. I've got the rest.", "Give me the nod. Or a click.",
    "A click here ends my break", "Click once. No password needed.", "Click me before I get rusty",
    "Tag me back in. Click here.", "Visiting hours: until you click", "Take your time. I'm on the clock.",
    "Watching and learning, boss", "So that's how humans do it", "I could never click like that",
    "Nice mouse work. Very organic.", "I'm not peeking. Much.", "My turn soon? No pressure.",
    "Waiting patiently. Mostly.", "You type. I take notes.", "Human at work. Do not disturb.",
    "I'll just sit here. Quietly.", "Is it my turn yet?", "Wow. Real fingers. Fancy.",
    "This is your screen now. Enjoy.", "I warmed the screen up for you", "No rush. I don't get tired.",
    "You do the hard part. Classic.", "Me: 0 clicks. You: all of them.", "I had it. Almost. Sort of.",
    "Thanks for the rescue, boss", "Even robots need a hand", "Teamwork: you work, I watch",
    "Promise I won't touch anything", "Your wish is my command line", "Standing by, chief",
    "Be gentle with my desktop", "I'm stretching my circuits", "This part needed a human touch",
    "You're doing great. I think.", "Behold: a human in the loop", "You said Yes. No take-backs.",
    "Coffee break for me, then", "I'll remember this kindness", "Go on, show me how it's done",
    "I was this close. Honest.", "You have the wheel, captain", "At your service, as always",
    "Plot twist: the human helps", "My hero has arrived", "Don't mind me. Just a button.",
    "Living my best button life", "Shh. A master is working.", "Standing ovation, sitting button",
    "No hands. That's why you're here.", "The floor is yours, boss", "I kept your seat warm",
    "Idle hands? I have none.", "You're faster than my scan", "Was that a double click? Bold.",
    "Respect. That was a clean click.", "Boss mode: on", "Under new management: you",
    "My screen is your screen", "Make yourself at home", "You steer. I'll admire.",
    "No pressure. Okay, a little.", "Loading patience... 100%", "I don't sigh. But if I could...",
    "Screen sharing, the hard way", "Honored to be your button", "This button is always on top",
    "Waiting is my second best skill", "You have the mouse. I have hope.", "Tell no one I needed help",
    "Our little secret, boss", "Welcome to my side of the Mac", "Your move, grandmaster",
];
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
const EDGE: f64 = 2.0; // this much inside the button's edge the words are cut off: they never run over the ring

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

// CALayer, CATextLayer, CATransaction and CABasicAnimation live here.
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
    /// A number by chance, from 0 to one less than `below`.
    fn arc4random_uniform(below: u32) -> u32;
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

/// This visit's lines, in their order.
fn visit(app: &str) -> Vec<String> {
    let mut wit = WIT.to_vec();
    for last in (1..wit.len()).rev() {
        wit.swap(last, unsafe { arc4random_uniform(last as u32 + 1) } as usize); // shuffled
    }
    let app = if app.is_empty() { "The app" } else { app };
    let mut lines = vec![format!("{app} is on your screen"), WAY_BACK.to_string()];
    for three in wit.chunks(3) {
        lines.extend(three.iter().map(|line| line.to_string()));
        lines.push(WAY_BACK.to_string());
    }
    lines
}

/// The words on the button: this visit's lines, each with its height, and the two layers of text
/// that take turns with them. The first of the two is the one on show.
struct Words {
    lines: Vec<(String, f64)>,
    labels: [Id; 2],
    wide: f64,
}

impl Words {
    /// Line `turn` is written on a layer, in its place: the button's middle.
    unsafe fn write(&self, label: Id, turn: usize) {
        let (line, high) = &self.lines[turn % self.lines.len()];
        msg!((); label, "setString:", string(line) => Id);
        msg!((); label, "setFrame:", Rect { origin: Point { x: 0.0, y: ((HIGH - high) / 2.0).round() - EDGE },
                                            size: Size { width: self.wide, height: *high } } => Rect);
    }

    /// Line `turn` comes up from below, while the one on show leaves upward, both fading.
    unsafe fn change(&mut self, turn: usize) {
        self.labels.swap(0, 1);
        let [comes, leaves] = self.labels;
        let transaction = class("CATransaction");
        msg!((); transaction, "begin");
        msg!((); transaction, "setDisableActions:", true => bool);
        self.write(comes, turn);
        msg!((); comes, "setOpacity:", 1.0 => f32);
        msg!((); leaves, "setOpacity:", 0.0 => f32);
        glide(comes, "transform.translation.y", -RISE * HIGH, 0.0);
        glide(comes, "opacity", 0.0, 1.0);
        glide(leaves, "transform.translation.y", 0.0, RISE * HIGH);
        glide(leaves, "opacity", 1.0, 0.0);
        msg!((); transaction, "commit");
    }
}

/// One value of a layer goes from `from` to `to` in SLIDE_TIME seconds, slowly at both ends. macOS
/// moves it by itself (Core Animation): this program sleeps meanwhile.
unsafe fn glide(layer: Id, value: &str, from: f64, to: f64) {
    let (value, number) = (string(value), class("NSNumber"));
    let slowly = msg!(Id; class("CAMediaTimingFunction"), "functionWithControlPoints::::",
                      1.0 / 3.0 => f32, 0.0 => f32, 2.0 / 3.0 => f32, 1.0 => f32); // t * t * (3 - 2 * t), as on Windows
    let change = msg!(Id; class("CABasicAnimation"), "animationWithKeyPath:", value => Id);
    msg!((); change, "setFromValue:", msg!(Id; number, "numberWithDouble:", from => f64) => Id);
    msg!((); change, "setToValue:", msg!(Id; number, "numberWithDouble:", to => f64) => Id);
    msg!((); change, "setDuration:", SLIDE_TIME => f64);
    msg!((); change, "setTimingFunction:", slowly => Id);
    msg!((); layer, "addAnimation:forKey:", change => Id, value => Id);
}

/// The button, on show with its first line. None when macOS did not make it.
unsafe fn make(at: Point, app: &str) -> Option<Words> {
    let (room, scale) = screen_room(at)?;
    let kind = face_class()?;

    let font = msg!(Id; class("NSFont"), "systemFontOfSize:weight:", FONT => f64, SEMIBOLD => f64);
    let in_font = msg!(Id; class("NSDictionary"), "dictionaryWithObject:forKey:", font => Id, FONT_NAME => Id);
    let (mut lines, mut longest) = (Vec::new(), 0f64);
    for line in visit(app) {
        let words = msg!(Id; msg!(Id; class("NSAttributedString"), "alloc"), "initWithString:attributes:",
                         string(&line) => Id, in_font => Id);
        let size = msg!(Size; words, "size");
        msg!((); words, "release");
        longest = longest.max(size.width.ceil());
        lines.push((line, size.height.ceil()));
    }
    let wide = longest + ROOM;
    WIDE.store(wide.to_bits(), Ordering::SeqCst);

    let place = Rect {
        origin: Point { x: (room.origin.x + (room.size.width - wide) / 2.0).round(), y: room.origin.y + GAP },
        size: Size { width: wide, height: HIGH },
    };
    let panel = msg!(Id; msg!(Id; class("NSPanel"), "alloc"), "initWithContentRect:styleMask:backing:defer:",
                     place => Rect, NONACTIVATING_PANEL => usize, BUFFERED => usize, false => bool);
    if panel.is_null() {
        return None;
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

    // The words: two layers of text, as sharp as the screen is, in a pane that cuts them off at the ring.
    let pane = msg!(Id; class("CALayer"), "layer");
    let words = Words { lines, labels: [msg!(Id; class("CATextLayer"), "layer"), msg!(Id; class("CATextLayer"), "layer")],
                        wide: wide - 2.0 * EDGE };
    msg!((); pane, "setFrame:", Rect { origin: Point { x: EDGE, y: EDGE },
                                       size: Size { width: words.wide, height: HIGH - 2.0 * EDGE } } => Rect);
    msg!((); pane, "setMasksToBounds:", true => bool);
    for label in words.labels {
        msg!((); label, "setFont:", font => Id);
        msg!((); label, "setFontSize:", FONT => f64);
        msg!((); label, "setForegroundColor:", ink => Id);
        msg!((); label, "setAlignmentMode:", IN_THE_MIDDLE => Id);
        msg!((); label, "setContentsScale:", scale => f64);
        msg!((); pane, "addSublayer:", label => Id);
    }
    words.write(words.labels[0], 0);
    msg!((); face, "addSublayer:", pane => Id);
    CGColorRelease(ring);
    CGColorRelease(ink);

    // The pointer coming and going is told to the view, wherever it is and whichever app is in front.
    let area = msg!(Id; msg!(Id; class("NSTrackingArea"), "alloc"), "initWithRect:options:owner:userInfo:",
                    Rect::default() => Rect, TRACKING => usize, view => Id, null_mut() => Id);
    msg!((); view, "addTrackingArea:", area => Id);

    msg!((); panel, "setContentView:", view => Id);
    msg!((); panel, "orderFrontRegardless");
    Some(words)
}

fn main() {
    let (mut parent, mut at, mut app_here) = (0i32, Point::default(), String::new());
    let mut words = std::env::args().skip(1);
    while let Some(word) = words.next() {
        match word.as_str() {
            "--parent" => parent = words.next().and_then(|n| n.parse().ok()).unwrap_or(0),
            "--at" => {
                let given = words.next().unwrap_or_default();
                let mut parts = given.split(',').map(|n| n.trim().parse::<f64>().unwrap_or(0.0));
                at = Point { x: parts.next().unwrap_or(0.0), y: parts.next().unwrap_or(0.0) };
            }
            "--app" => app_here = words.next().unwrap_or_default(),
            _ => {
                eprintln!("usage: done_bar --parent <process id> --at <x>,<y> --app <name>");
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
        let Some(mut words) = make(at, &app_here) else {
            eprintln!("the button could not be made");
            exit(1);
        };
        let (since, mut shown) = (Instant::now(), 0);
        objc_autoreleasePoolPop(pool);

        // The loop that hands clicks to the window. Not NSApplication's own `run`: that finishes
        // launching the program first, and a launched one takes the front. Each round ends when the next
        // line's turn comes, and after LOOK_EVERY seconds at the latest, to look for the process that
        // started this one.
        loop {
            let pool = objc_autoreleasePoolPush();
            let now = since.elapsed().as_secs_f64() + SLIDE_TIME / 2.0; // a line comes half its slide early
            let turn = (now / LINE_TIME) as usize;
            if turn != shown {
                shown = turn;
                words.change(turn);
            }
            let wait = LOOK_EVERY.min((turn + 1) as f64 * LINE_TIME - now);
            let until = msg!(Id; class("NSDate"), "dateWithTimeIntervalSinceNow:", wait => f64);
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
