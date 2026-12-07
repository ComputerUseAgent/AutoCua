// What the controller's tools do on the second display (Agent screen): clicks, keys and typed text
// with no pointer and no keyboard of yours, the scan, the orders --serve takes for them, and their
// self-test (--computer-use and --scan).
//
// This file is no program of its own and no part of the Rust crate. The Agent screen file,
// AutoCua/agent_screen/mac/Mac_CUA.rs, only makes the Agent screen: the display, the apps on it and its
// pictures. It takes this file in at its end (include!), so the two are built into the one program,
// and this file uses the Agent screen file's small helpers (`msg!`, `Cf`, `ax_get`, the list of windows,
// the apps that were started). The tools of the Mac controller (AutoCua/mac/controller/service.py)
// reach it through the orders of `Tools::order`, when Agent screen is picked.
//
// Input, with no pointer and no keyboard of yours: every event is handed
// straight to the one app it is for, by process id, and only to apps this
// program started. The app believes it is active. macOS does not: nothing
// comes in front, and your typing stays with your own app. Seen arriving,
// each read back from the app: clicks, a double and a triple click, a drag,
// the wheel, typed text with accents and an emoji, Escape, Cmd+A and Cmd+Up.
//   - No right click, and nothing that opens a menu is pressed: while a
//     menu of an app that is not in front is open, macOS sends YOUR keyboard
//     to that app (seen). A click at a pop-up button would still open one.
//   - No Shift+click (tried four ways). Copy and paste would use your
//     clipboard: neither was sent in a test.
//   - Never sent: Option+Cmd+H, Cmd+Q with one more modifier and
//     Option+Cmd+Escape. They would act on your whole session.
//
// The scan: what Accessibility finds to click or type in, in the windows of
// the started apps, numbered on a picture. It can be pressed, and a text can
// be set, through Accessibility alone. No other app is ever asked: its
// window on the display is only listed, under the name macOS has for it.
//
// It stands on two parts of macOS that Apple does not document: event field 51 with
// CGEventSetWindowLocation, and SLPSPostEventRecordTo. Each is named where it is used.

// The functions of macOS that only the tools use. The Agent screen file declares the others.

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFArrayCreate(alloc: *const c_void, values: *const *const c_void, count: isize, callbacks: *const Table) -> Id;
    fn CFDictionaryCreate(alloc: *const c_void, keys: *const *const c_void, values: *const *const c_void,
                          count: isize, key_callbacks: *const Table, value_callbacks: *const Table) -> Id;
    fn CFAttributedStringCreate(alloc: *const c_void, text: Id, attributes: Id) -> Id;
    #[link_name = "kCFBooleanTrue"]
    static TRUE: Id;
    #[link_name = "kCFTypeArrayCallBacks"]
    static ARRAY_OF_OBJECTS: Table;
    #[link_name = "kCFTypeDictionaryKeyCallBacks"]
    static KEYS_ARE_OBJECTS: Table;
    #[link_name = "kCFTypeDictionaryValueCallBacks"]
    static VALUES_ARE_OBJECTS: Table;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGBitmapContextCreateImage(context: Id) -> Id;
    fn CGContextStrokeRectWithWidth(context: Id, rect: Rect, width: f64);
    fn CGContextSetTextPosition(context: Id, x: f64, y: f64);
    fn CGEventSourceCreate(state: i32) -> Id;
    fn CGEventCreateMouseEvent(source: Id, kind: u32, at: Point, button: u32) -> Id;
    fn CGEventCreateKeyboardEvent(source: Id, key: u16, down: bool) -> Id;
    /// The wheel event with a fixed list of values. The one without the 2 is variadic.
    fn CGEventCreateScrollWheelEvent2(source: Id, units: u32, wheels: u32, wheel1: i32, wheel2: i32,
                                      wheel3: i32) -> Id;
    fn CGEventSetIntegerValueField(event: Id, field: u32, value: i64);
    fn CGEventSetFlags(event: Id, flags: u64);
    fn CGEventGetFlags(event: Id) -> u64;
    fn CGEventSetLocation(event: Id, at: Point);
    fn CGEventKeyboardSetUnicodeString(event: Id, length: usize, units: *const u16);
    /// The letters a key event carries: void (CGEventRef, UniCharCount max, UniCharCount *length, UniChar *).
    fn CGEventKeyboardGetUnicodeString(event: Id, max: usize, length: *mut usize, units: *mut u16);
    fn CGEventPostToPid(pid: i32, event: Id);
}

// CoreText draws the numbers on the scan's picture.
#[link(name = "CoreText", kind = "framework")]
extern "C" {
    fn CTFontCreateWithName(name: Id, size: f64, matrix: *const c_void) -> Id;
    fn CTFontGetAscent(font: Id) -> f64;
    fn CTLineCreateWithAttributedString(text: Id) -> Id;
    fn CTLineDraw(line: Id, context: Id);
    #[link_name = "kCTFontAttributeName"]
    static FONT_OF_TEXT: Id;
    #[link_name = "kCTForegroundColorFromContextAttributeName"]
    static COLOR_OF_TEXT_FROM_CANVAS: Id;
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXUIElementGetTypeID() -> usize;
    fn AXUIElementCopyMultipleAttributeValues(element: Id, attributes: Id, options: u32, values: *mut Id) -> i32;
    fn AXUIElementCopyParameterizedAttributeValue(element: Id, attribute: Id, parameter: Id,
                                                  value: *mut Id) -> i32;
    fn AXUIElementIsAttributeSettable(element: Id, attribute: Id, settable: *mut u8) -> i32;
    fn AXUIElementCopyActionNames(element: Id, names: *mut Id) -> i32;
    fn AXUIElementPerformAction(element: Id, action: Id) -> i32;
}

/// AXError _AXUIElementGetWindow(AXUIElementRef, CGWindowID *): the window an element is in,
/// under the id macOS's window list has for it.
type WindowOfElement = unsafe extern "C" fn(Id, *mut u32) -> i32;

// Event kinds, fields and flags, as CGEventTypes.h numbers them.
const LEFT_DOWN: u32 = 1;
const LEFT_UP: u32 = 2;
const LEFT_DRAGGED: u32 = 6;
const LEFT_BUTTON: u32 = 0;
const PRIVATE_STATE: i32 = -1; // kCGEventSourceStatePrivate: none of the keys you hold get into its events
const WHEEL_LINES: u32 = 1; // kCGScrollEventUnitLine
const FIELD_CLICKS: u32 = 1; // kCGMouseEventClickState
const FIELD_BUTTON: u32 = 3; // kCGMouseEventButtonNumber
const FIELD_WINDOW: u32 = 51; // not in Apple's headers: the window the event is for
const SHIFT: u64 = 0x2_0000; // kCGEventFlagMaskShift
const CONTROL: u64 = 0x4_0000; // kCGEventFlagMaskControl
const OPTION: u64 = 0x8_0000; // kCGEventFlagMaskAlternate
const COMMAND: u64 = 0x10_0000; // kCGEventFlagMaskCommand
const KEYS_OWN_FLAGS: u64 = 0x20_0000 | 0x80_0000; // number pad and fn: what an arrow key carries by itself

// Virtual key codes (Events.h in HIToolbox) of keys that are the same in every keyboard
// layout. The key of a letter is looked up, see `key_for`.
const TEXT_KEY: u16 = 0; // the key a typed character rides on when your layout has no key for it
const KEY_RETURN: u16 = 36;
const KEY_TAB: u16 = 48;
const KEY_SPACE: u16 = 49;
const KEY_ESCAPE: u16 = 53;
const KEY_UP: u16 = 126;
// Where H and Q are on every ANSI and ISO keyboard, whatever letter the layout gives the key.
const KEY_H: u16 = 4;
const KEY_Q: u16 = 12;

// The bits of AXMenuItemCmdModifiers, which has Cmd in every shortcut unless bit 8 says no.
const MENU_SHIFT: f64 = 1.0;
const MENU_OPTION: f64 = 2.0;
const MENU_CONTROL: f64 = 4.0;
const MENU_NO_COMMAND: f64 = 8.0;

const AX_RECT: u32 = 3;
const AX_RANGE: u32 = 4;
const NUMBER_F64: isize = 6;
const NOT_ANSWERING: i32 = -25204; // kAXErrorCannotComplete: the app did not answer in time
const NO_SUCH_ACTION: i32 = -25206; // kAXErrorActionUnsupported

/// The same four bytes a pixel, the fourth meaning nothing: a picture with no see-through parts.
const NO_SEE_THROUGH: u32 = ORDER_32_LITTLE | ALPHA_SKIPPED_FIRST;

/// CFRange: a run of a text, counted in UTF-16 units as Accessibility does.
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
struct Range {
    start: isize,
    length: isize,
}

// The functions of macOS that are not in Apple's headers, each with its exact
// type. They are looked up by name while running, never linked.
/// void CGEventSetWindowLocation(CGEventRef, CGPoint): where in its window an event is.
type SetWindowLocation = unsafe extern "C" fn(Id, Point);
/// OSStatus SLPSPostEventRecordTo(const ProcessSerialNumber *, const uint8_t *record)
type PostRecord = unsafe extern "C" fn(*const Serial, *const u8) -> i32;
/// OSStatus GetProcessForPID(pid_t, ProcessSerialNumber *)
type SerialOfPid = unsafe extern "C" fn(i32, *mut Serial) -> i32;
// ---------------------------------------------------------------- the scan's picture

const LABEL_HEIGHT: f64 = 13.0; // the numbers on the scan's picture, in points

/// A picture of the display with the scan's elements numbered on it, the
/// way the agent's screenshot marks them: a magenta rectangle around each,
/// 2 pixels thick, and its number in bold in its top left corner. The
/// picture is in the display's own pixels: each place is moved by the
/// display's origin and multiplied by the pixels a point has there (1, or 2
/// on a Retina display, where the line and the numbers are twice as big too).
unsafe fn draw_boxes(picture: &Picture, bounds: &Rect, items: &[Found]) -> Res<Picture> {
    let (width, height) = picture.size();
    let scale = width as f64 / bounds.size.width.max(1.0);
    let space = Cf(CGColorSpaceCreateDeviceRGB());
    let made = Cf(CGBitmapContextCreate(null_mut(), width, height, 8, 0, space.0, NO_SEE_THROUGH));
    let canvas = made.0;
    if canvas.is_null() {
        return Err(format!("could not make a {width}x{height} picture"));
    }
    let whole = Rect { origin: Point::default(), size: Size { width: width as f64, height: height as f64 } };
    CGContextDrawImage(canvas, whole, picture.0);
    CGContextSetRGBStrokeColor(canvas, 1.0, 0.0, 1.0, 1.0);
    CGContextSetRGBFillColor(canvas, 1.0, 0.0, 1.0, 1.0); // the numbers take the canvas's fill color

    let face = Cf(cf_string("Arial-BoldMT"));
    let font = Cf(CTFontCreateWithName(face.0, LABEL_HEIGHT * scale, null()));
    let keys = [FONT_OF_TEXT as *const c_void, COLOR_OF_TEXT_FROM_CANVAS as *const c_void];
    let values = [font.0 as *const c_void, TRUE as *const c_void];
    let look = Cf(CFDictionaryCreate(null(), keys.as_ptr(), values.as_ptr(), 2, &KEYS_ARE_OBJECTS,
                                     &VALUES_ARE_OBJECTS));
    let ascent = CTFontGetAscent(font.0);

    for (n, item) in items.iter().enumerate() {
        let left = ((item.place.origin.x - bounds.origin.x) * scale).round();
        let top = ((item.place.origin.y - bounds.origin.y) * scale).round();
        let (w, h) = ((item.place.size.width * scale).round(), (item.place.size.height * scale).round());
        // The canvas counts from its bottom left corner, the screens from their top left.
        // A line is drawn around its middle: half its thickness in, and it stays inside the element.
        let line = 2.0 * scale;
        let edge = Rect { origin: Point { x: left + line / 2.0, y: height as f64 - top - h + line / 2.0 },
                          size: Size { width: (w - line).max(0.0), height: (h - line).max(0.0) } };
        CGContextStrokeRectWithWidth(canvas, edge, line);
        let text = Cf(cf_string(&format!("[{}]", n + 1)));
        let styled = Cf(CFAttributedStringCreate(null(), text.0, look.0));
        let label = Cf(CTLineCreateWithAttributedString(styled.0));
        CGContextSetTextPosition(canvas, left + 3.0 * scale, height as f64 - top - 2.0 * scale - ascent);
        CTLineDraw(label.0, canvas);
    }
    let image = CGBitmapContextCreateImage(canvas);
    if image.is_null() { Err("could not make the numbered picture".to_string()) } else { Ok(Picture(image)) }
}

// ---------------------------------------------------------------- input without your mouse or keyboard

/// What sends the agent's input. Made once, for the apps it may send to.
struct Input {
    /// The apps input may go to, each with its birth: push a process here
    /// when an app is started. Nothing is ever sent to a process that is not
    /// in this list, nor to a later one that got the id of one that ended.
    apps: Vec<Process>,
    /// The second display: the agent's own pointer is kept in its points.
    display: u32,
    /// A private event source for the mouse and the wheel: its events carry
    /// none of the keys you hold down. Key presses get a new one each.
    source: Id,
    set_window_location: SetWindowLocation,
    post_record: PostRecord,
    serial_of_pid: SerialOfPid,
    /// Per app, the window that was made key inside it.
    key_windows: Vec<(i32, u32)>,
}

impl Drop for Input {
    fn drop(&mut self) {
        unsafe { CFRelease(self.source) }
    }
}

/// Whether an app believes it is the active one. None when it does not say.
/// After `prepare` it does, while macOS still has your app in front.
unsafe fn believes_active(pid: i32) -> Option<bool> {
    if AXIsProcessTrusted() == 0 {
        return None;
    }
    ax_bool(ax_app(pid).0, "AXFrontmost")
}

/// A shortcut that would reach beyond the agent's own apps, with what it
/// does. The app would take it from its own menu bar and act on your whole
/// session, so it is never sent. Not tried, on purpose: this function is
/// only ever asked. A key counts as H or Q when it gives that letter with
/// nothing held in your keyboard layout, or when it is the key where that
/// letter is on every keyboard: a menu goes by the letter the key gives with
/// Cmd held, and in some layouts that is another one. A key whose letter is
/// not known (Return, Tab, the space bar, a key macOS gave no letter for) is
/// refused with Cmd and one more modifier: it cannot be told from those.
/// Only run on this Mac's keyboard layout, where both ways name the same keys.
/// Hide Others and Force Quit are refused with Shift or Control held too:
/// the Apple menu has a second Force Quit for that.
/// Not covered: the shortcuts an app takes for its Services menu (Shift+Cmd+Y
/// makes a Sticky, Shift+Cmd+M opens a man page in Terminal). They would
/// start another app in front of yours. No step of this file sends one.
unsafe fn reaches_your_side(keycode: u16, flags: u64) -> Option<&'static str> {
    let held = flags & (SHIFT | CONTROL | OPTION | COMMAND);
    let option_and_command = held & (OPTION | COMMAND) == OPTION | COMMAND;
    let letter = key_letter(keycode);
    let is = |name: &str, place: u16| letter.as_deref() == Some(name) || keycode == place;
    if is("H", KEY_H) && option_and_command {
        return Some("Hide Others hides every app of yours");
    }
    if is("Q", KEY_Q) && held & COMMAND != 0 && held != COMMAND {
        return Some("it logs you out or locks your screen");
    }
    if keycode == KEY_ESCAPE && option_and_command {
        return Some("it opens Force Quit on your screen");
    }
    if letter.is_none() && held & COMMAND != 0 && held != COMMAND {
        return Some("the letter of its key is not known, so it cannot be told from Hide Others or Log Out");
    }
    None
}

/// The letter a key gives with nothing held, in your keyboard layout, as a
/// capital: "A" for key 0. It is how a menu names the key of its shortcut.
/// macOS works the letters out on the main thread only (seen: asked on
/// another thread, key 0 came back with no letter). So the letters of all
/// keys are read by the first call and kept, and that first call has to come
/// from the main thread.
unsafe fn key_letter(keycode: u16) -> Option<String> {
    static LETTERS: OnceLock<Vec<Option<String>>> = OnceLock::new();
    let read = |key: u16| {
        // a new source for every key: a used one puts its last flags into what it makes
        let source = Cf(CGEventSourceCreate(PRIVATE_STATE));
        let event = Cf(CGEventCreateKeyboardEvent(source.0, key, true));
        if event.0.is_null() {
            return None;
        }
        let (mut units, mut count) = ([0u16; 4], 0usize);
        CGEventKeyboardGetUnicodeString(event.0, units.len(), &mut count, units.as_mut_ptr());
        let letter = String::from_utf16_lossy(&units[..count.min(units.len())]).to_uppercase();
        if letter.trim().is_empty() { None } else { Some(letter) }
    };
    LETTERS.get_or_init(|| (0..128).map(read).collect()).get(keycode as usize).cloned().flatten()
}

/// The key that gives a letter in your keyboard layout: key 0 for "A" on a
/// QWERTY keyboard, key 12 on an AZERTY one.
unsafe fn key_for(letter: &str) -> Res<u16> {
    (0..128).find(|&key| key_letter(key).as_deref() == Some(letter))
        .ok_or(format!("your keyboard layout has no key for {}", quote(letter)))
}

/// The key a character is typed with in your keyboard layout, and the flags
/// held with it: the key that gives it with nothing held (a small letter, a
/// digit, a full stop), and that key with Shift for a capital letter. A
/// character your layout has no such key for rides on TEXT_KEY. The event
/// carries the character itself either way (see `type_text`), so the key
/// only says which key it was to an app that asks.
unsafe fn key_of(letter: char) -> (u16, u64) {
    if letter == ' ' {
        return (KEY_SPACE, 0);
    }
    let capital: String = letter.to_uppercase().collect();
    match (0..128u16).find(|&key| key_letter(key).as_deref() == Some(capital.as_str())) {
        Some(key) => (key, if letter.is_uppercase() { SHIFT } else { 0 }),
        None => (TEXT_KEY, 0),
    }
}

impl Input {
    unsafe fn new(display: u32, apps: &[Process]) -> Res<Input> {
        let no_click = "a click cannot reach an app that is not in front";
        let no_key_window = "a window cannot be made key inside its app";
        let set_window_location = needed_function("CGEventSetWindowLocation", no_click)?;
        let post_record = needed_function("SLPSPostEventRecordTo", no_key_window)?;
        let serial_of_pid = needed_function("GetProcessForPID", no_key_window)?;
        let source = CGEventSourceCreate(PRIVATE_STATE);
        if source.is_null() {
            return Err("macOS gave no event source".to_string());
        }
        Ok(Input {
            apps: apps.to_vec(),
            display,
            source,
            set_window_location: std::mem::transmute::<*mut c_void, SetWindowLocation>(set_window_location),
            post_record: std::mem::transmute::<*mut c_void, PostRecord>(post_record),
            serial_of_pid: std::mem::transmute::<*mut c_void, SerialOfPid>(serial_of_pid),
            key_windows: Vec::new(),
        })
    }

    /// Whether a process id is that of one of the agent's apps.
    fn knows(&self, pid: i32) -> bool {
        self.apps.iter().any(|app| app.pid == pid)
    }

    /// An error in words when a process is not one of the agent's apps, or
    /// when that app has ended: its id may be another process's by now.
    /// Everything that sends asks this first.
    unsafe fn ours(&self, pid: i32) -> Res<()> {
        match self.apps.iter().find(|app| app.pid == pid) {
            Some(app) if alive(app) => Ok(()),
            Some(_) => Err(format!("process {pid} has ended: nothing is sent to it")),
            None => Err(format!("process {pid} is not one of the agent's apps")),
        }
    }

    /// The front-most window of our apps that holds a point. Where two of
    /// them overlap, the one macOS draws on top gets the click, as it would
    /// from a mouse. A window of another app that lies over it does not
    /// count: the events go to the app by its process id, so they arrive
    /// under a window that covers it.
    unsafe fn window_at(&self, x: f64, y: f64) -> Res<Window> {
        windows_on_screen().into_iter()
            .find(|w| self.knows(w.pid) && holds(&w.frame, x, y) && !is_menu_bar_piece(w))
            .ok_or(format!("none of the apps has a window at {x:.0},{y:.0}"))
    }

    /// The front-most ordinary window an app has on screen.
    unsafe fn front_window_of(&self, pid: i32) -> Option<Window> {
        windows_on_screen().into_iter().find(|w| w.pid == pid && w.layer == 0 && !is_menu_bar_piece(w))
    }

    /// Make a window key inside its own app. Three event records go to the
    /// app. The first says "you are in focus, with this window". The other
    /// two are a mouse down and up for that window that land nowhere:
    /// without them the first real click only wakes the window and is lost.
    /// The app then believes it is active. macOS does not: no process comes
    /// in front, no window is raised, and your typing still goes to your own
    /// app.
    unsafe fn prepare(&mut self, pid: i32, window: u32) -> Res<()> {
        self.ours(pid)?;
        let mut serial = Serial::default();
        if (self.serial_of_pid)(pid, &mut serial) != 0 {
            return Err(format!("process {pid} is not an app macOS knows"));
        }
        let mut record = [0u8; 0xF8];
        record[0x04] = 0xF8; // the length of the record
        record[0x3C..0x40].copy_from_slice(&window.to_le_bytes());
        let mut focus = record;
        focus[0x08] = 0x0D; // the kind: focus
        focus[0x8A] = 0x01; // 1 gives the focus, 2 takes it away
        let mut failed = (self.post_record)(&serial, focus.as_ptr());
        record[0x3A] = 0x10;
        record[0x20..0x30].fill(0xFF); // a place that is in no window
        for mouse in [LEFT_DOWN as u8, LEFT_UP as u8] {
            record[0x08] = mouse;
            failed |= (self.post_record)(&serial, record.as_ptr());
        }
        if failed != 0 {
            return Err(format!("macOS did not take the records for window {window} (error {failed})"));
        }
        self.key_windows.retain(|&(app, _)| app != pid);
        self.key_windows.push((pid, window));
        sleep(0.05); // the app takes them in
        Ok(())
    }

    /// Before a click: prepare its window when it needs it, which is when it
    /// is not the one that was made key in its app, or when the app says it
    /// is not active any more. Menus and other popups (layer above 0) are
    /// left alone: their app is following them already.
    unsafe fn ready(&mut self, window: &Window) -> Res<()> {
        self.ours(window.pid)?;
        if window.layer != 0 {
            return Ok(());
        }
        let known = self.key_windows.contains(&(window.pid, window.id));
        if known && believes_active(window.pid) != Some(false) {
            return Ok(());
        }
        self.prepare(window.pid, window.id)
    }

    /// Before a key: make sure the app believes it is active, with its
    /// front-most window as the key one. Seen in a TextEdit that had never
    /// been clicked: typed text, Return, the arrows and Cmd+arrows arrived
    /// (its text view takes those itself), but Cmd+A selected nothing. A
    /// shortcut is taken by the menu bar, and that only listens in an app
    /// that believes it is active.
    unsafe fn ready_for_keys(&mut self, pid: i32) -> Res<()> {
        self.ours(pid)?;
        let prepared = self.key_windows.iter().any(|&(app, _)| app == pid);
        match believes_active(pid) {
            Some(true) => return Ok(()),
            None if prepared => return Ok(()),
            _ => {}
        }
        match self.front_window_of(pid) {
            Some(window) => self.prepare(pid, window.id),
            None => Ok(()), // no window on screen: the key goes out all the same
        }
    }

    /// One event of the left mouse button for a window, handed to the
    /// window's process. It says no modifier key is held. One that said
    /// Shift was tried for a Shift+click, four ways: TextEdit moved the
    /// caret and stretched nothing.
    unsafe fn mouse(&self, kind: u32, x: f64, y: f64, window: &Window, clicks: i64) -> Res<()> {
        self.ours(window.pid)?;
        let event = CGEventCreateMouseEvent(self.source, kind, Point { x, y }, LEFT_BUTTON);
        if event.is_null() {
            return Err("macOS made no mouse event".to_string());
        }
        CGEventSetIntegerValueField(event, FIELD_CLICKS, clicks);
        CGEventSetIntegerValueField(event, FIELD_BUTTON, LEFT_BUTTON as i64);
        CGEventSetIntegerValueField(event, FIELD_WINDOW, window.id as i64);
        // the point inside the window, from the window's top left
        (self.set_window_location)(event, Point { x: x - window.frame.origin.x, y: y - window.frame.origin.y });
        CGEventSetFlags(event, 0);
        CGEventPostToPid(window.pid, event);
        CFRelease(event);
        Ok(())
    }

    /// The agent acted at a point: its own pointer, the one the viewer
    /// draws, goes there, and the keeper looks often for a window that
    /// opens now.
    unsafe fn acted_at(&self, x: f64, y: f64) {
        let screen = CGDisplayBounds(self.display).origin;
        set_pointer(Some(Point { x: x - screen.x, y: y - screen.y }));
        expect_window();
    }

    /// The agent is about to act at a point: its own pointer travels there
    /// first, and the action waits until it has arrived, as the browser
    /// agent's arrow lands before its press goes out (CURSOR_MOVE_SECONDS in
    /// browser/controller/service.rs). So whoever watches sees where the
    /// agent is going before it acts. Gives back whether it travelled and
    /// time went by. It does not while nobody watches the pictures as a film
    /// (`send_pointer` in Mac_CUA.rs): the action then goes out at once, and
    /// the pointer is put there after it, as before (`acted_at`).
    unsafe fn goes_to(&self, x: f64, y: f64) -> bool {
        let screen = CGDisplayBounds(self.display).origin;
        let travels = send_pointer(Point { x: x - screen.x, y: y - screen.y });
        if travels {
            sleep(MOUSE_TRAVEL);
        }
        travels
    }

    /// `clicks` clicks of the left button at a point. Gives back the window
    /// they went to. There is no right click in this file. It was seen to
    /// open the menu, but while a menu of an app that is not in front is
    /// open, macOS sends YOUR keyboard to that app (seen from 60 ms after
    /// the click until the menu closed).
    unsafe fn press(&mut self, x: f64, y: f64, clicks: i64) -> Res<Window> {
        let mut window = self.window_at(x, y)?; // nothing to click there: said before the pointer sets off
        if self.goes_to(x, y) {
            window = self.window_at(x, y)?; // time went by: the window at the point is looked up again
        }
        self.ready(&window)?;
        for click in 1..=clicks {
            self.mouse(LEFT_DOWN, x, y, &window, click)?;
            sleep(0.03); // none is needed (seen with 0), a real click has one
            self.mouse(LEFT_UP, x, y, &window, click)?;
            if click < clicks {
                sleep(0.08); // well inside the double click time
            }
        }
        self.acted_at(x, y);
        Ok(window)
    }

    /// A left click at a point. Your pointer does not move.
    unsafe fn click_at(&mut self, x: f64, y: f64) -> Res<Window> {
        self.press(x, y, 1)
    }

    /// A double click at a point: selects a word in a text.
    unsafe fn double_click_at(&mut self, x: f64, y: f64) -> Res<Window> {
        self.press(x, y, 2)
    }

    /// A triple click at a point: selects a whole line of a text.
    unsafe fn triple_click_at(&mut self, x: f64, y: f64) -> Res<Window> {
        self.press(x, y, 3)
    }

    /// The app of the agent that your keyboard goes to at this moment, when
    /// one has it: an open menu takes it, and what you type then goes into
    /// the menu. None is the good answer.
    unsafe fn has_your_keyboard(&self) -> Option<i32> {
        keyboard_process().filter(|&pid| self.knows(pid))
    }

    /// When an app of the agent has your keyboard: close what took it with
    /// the Escape key, three times at most, and wait until your own app has
    /// it again. Gives back whether there was something to close. Nothing
    /// is brought in front for it. (To ask macOS for it directly was tried:
    /// SLPSReleaseKeyFocus from this program gave 0 and changed nothing.)
    /// Seen in pieces: Escape closed the menu, and your keyboard was with
    /// your app again 275 ms later. As a whole it has not run: no step of
    /// this file opens a menu.
    unsafe fn give_keyboard_back(&mut self) -> Res<bool> {
        let mut had_it = false;
        for _ in 0..3 {
            let Some(pid) = self.has_your_keyboard() else { break };
            had_it = true;
            self.press_key(pid, KEY_ESCAPE, 0, &[])?;
            let deadline = Instant::now() + Duration::from_millis(600);
            while self.has_your_keyboard() == Some(pid) && Instant::now() < deadline {
                sleep(0.01);
            }
        }
        match self.has_your_keyboard() {
            Some(pid) => Err(format!("process {pid} still has your keyboard")),
            None => Ok(had_it),
        }
    }

    /// Press at one point, move to another in small steps, let go there.
    /// Both points count for the window under the first one.
    unsafe fn drag(&mut self, from_x: f64, from_y: f64, to_x: f64, to_y: f64) -> Res<Window> {
        let window = self.window_at(from_x, from_y)?;
        self.ready(&window)?;
        self.mouse(LEFT_DOWN, from_x, from_y, &window, 1)?;
        sleep(0.05);
        let steps = 12;
        for step in 1..=steps {
            let part = step as f64 / steps as f64;
            let (x, y) = (from_x + (to_x - from_x) * part, from_y + (to_y - from_y) * part);
            self.mouse(LEFT_DRAGGED, x, y, &window, 1)?;
            sleep(0.015);
        }
        self.mouse(LEFT_UP, to_x, to_y, &window, 1)?;
        self.acted_at(to_x, to_y);
        Ok(window)
    }

    /// Turn the mouse wheel at a point by lines: down when `lines` is above
    /// zero. The window needs no prepare for it.
    unsafe fn scroll_at(&mut self, x: f64, y: f64, lines: i32) -> Res<Window> {
        let window = self.window_at(x, y)?;
        self.ours(window.pid)?;
        let event = CGEventCreateScrollWheelEvent2(self.source, WHEEL_LINES, 1, -lines, 0, 0);
        if event.is_null() {
            return Err("macOS made no wheel event".to_string());
        }
        CGEventSetLocation(event, Point { x, y });
        CGEventSetIntegerValueField(event, FIELD_WINDOW, window.id as i64);
        (self.set_window_location)(event, Point { x: x - window.frame.origin.x, y: y - window.frame.origin.y });
        CGEventSetFlags(event, 0);
        CGEventPostToPid(window.pid, event);
        CFRelease(event);
        self.acted_at(x, y);
        Ok(window)
    }

    /// One key, down and up, for an app, with a text it carries when `units`
    /// is not empty. Every press gets an event source of its own. Seen: a
    /// source keeps the flags of the last event it posted (they reach it
    /// about 14 ms after the post) and puts them into every event it makes
    /// later. After a Left arrow, Cmd+A went out as Cmd+fn+number pad+A and
    /// no menu took it. After Shift+Right, the key A was made as a capital.
    unsafe fn press_key(&self, pid: i32, keycode: u16, flags: u64, units: &[u16]) -> Res<()> {
        self.ours(pid)?;
        let source = Cf(CGEventSourceCreate(PRIVATE_STATE));
        if source.0.is_null() {
            return Err("macOS gave no event source".to_string());
        }
        // both are made before one is posted, so the down cannot get into the up
        let events = [Cf(CGEventCreateKeyboardEvent(source.0, keycode, true)),
                      Cf(CGEventCreateKeyboardEvent(source.0, keycode, false))];
        if events.iter().any(|event| event.0.is_null()) {
            return Err("macOS made no key event".to_string());
        }
        for event in &events {
            // what was asked for and what the key carries by itself, nothing else
            CGEventSetFlags(event.0, flags | CGEventGetFlags(event.0) & KEYS_OWN_FLAGS);
            if !units.is_empty() {
                CGEventKeyboardSetUnicodeString(event.0, units.len(), units.as_ptr());
            }
        }
        for event in &events {
            CGEventPostToPid(pid, event.0);
            sleep(0.003);
        }
        expect_window(); // a key can open a window: the keeper looks often now
        Ok(())
    }

    /// Press and let go one key in an app, with modifier flags: COMMAND for
    /// Cmd, SHIFT | COMMAND for both. It goes to what has the keyboard
    /// inside that app. Your own keyboard is not used and your front app
    /// does not get it. The app works out the letter from the key and the
    /// flags itself (seen: key A with SHIFT typed a capital A, Control+E
    /// went to the end of the line).
    unsafe fn key(&mut self, pid: i32, keycode: u16, flags: u64) -> Res<()> {
        if let Some(why) = reaches_your_side(keycode, flags) {
            return Err(format!("this shortcut is not sent: {why}"));
        }
        self.ready_for_keys(pid)?;
        self.press_key(pid, keycode, flags, &[])
    }

    /// Type a text into an app at its caret: any Unicode. Every character is
    /// one key press of its own, on its key in your keyboard layout (see
    /// `key_of`), and the event carries the character. A line end is the
    /// Return key and a tab the Tab key. The app takes it as typing, so its
    /// own autocorrection applies: with "Capitalise words automatically" on
    /// in System Settings, TextEdit made "turn 1. turn 2." into "Turn 1.
    /// Turn 2.".
    ///
    /// One character a press, and not more: several on one key event are to
    /// a browser the text of an input method, not typing. Seen in Brave with
    /// 20 a press: a part of a page that only listens to keys (a canvas) got
    /// one key for all of them, with the last character and key code 229,
    /// and the text went into the field the caret was last in.
    unsafe fn type_text(&mut self, pid: i32, text: &str) -> Res<()> {
        self.ready_for_keys(pid)?;
        for letter in text.chars() {
            match letter {
                '\r' => {}
                '\n' => self.press_key(pid, KEY_RETURN, 0, &[])?,
                '\t' => self.press_key(pid, KEY_TAB, 0, &[])?,
                _ => {
                    let (mut pair, (key, flags)) = ([0u16; 2], key_of(letter));
                    self.press_key(pid, key, flags, letter.encode_utf16(&mut pair))?;
                }
            }
        }
        Ok(())
    }

    /// The other way to a shortcut, for an app that does not take the key:
    /// find the entry of the app's own menus that has this shortcut and
    /// press it through Accessibility. No key event is sent and no menu
    /// opens. The app has to believe it is active for this too: in a
    /// TextEdit that had never been clicked, Select All was switched off.
    /// The Apple menu is left out: its entries act on your whole session.
    /// Gives back the entry's title.
    unsafe fn menu_shortcut(&mut self, pid: i32, keycode: u16, flags: u64) -> Res<String> {
        if let Some(why) = reaches_your_side(keycode, flags) {
            return Err(format!("this shortcut is not pressed: {why}"));
        }
        self.ready_for_keys(pid)?;
        let letter = key_letter(keycode).ok_or(format!("key {keycode} has no letter a menu could name"))?;
        let mut held = 0.0;
        for (flag, bit) in [(SHIFT, MENU_SHIFT), (OPTION, MENU_OPTION), (CONTROL, MENU_CONTROL)] {
            if flags & flag != 0 {
                held += bit;
            }
        }
        if flags & COMMAND == 0 {
            held += MENU_NO_COMMAND;
        }
        let app = ax_app(pid);
        let bar = ax_get(app.0, "AXMenuBar").ok_or(format!("process {pid} shows no menu bar to Accessibility"))?;
        let has_it = |entry: Id| {
            ax_text(entry, "AXMenuItemCmdChar").as_deref() == Some(letter.as_str())
                && ax_number(entry, "AXMenuItemCmdModifiers") == Some(held)
        };
        let entry = ax_list(bar.0, "AXChildren").iter().skip(1) // the first is the Apple menu
            .find_map(|menu| ax_find(menu.0, 6, &has_it))
            .ok_or(format!("no menu of process {pid} has this shortcut"))?;
        let title = ax_text(entry.0, "AXTitle").unwrap_or_default();
        if ax_bool(entry.0, "AXEnabled") == Some(false) {
            return Err(format!("the menu entry {} is switched off now", quote(&title)));
        }
        match ax_do(entry.0, "AXPress") {
            0 => Ok(title),
            error => Err(format!("the menu entry {} did not take the press (Accessibility error {error})",
                                 quote(&title))),
        }
    }
}

// ---------------------------------------------------------------- Accessibility, and the agent's scan

unsafe fn ax_number(element: Id, name: &str) -> Option<f64> {
    let (value, mut number) = (ax_get(element, name)?, 0f64);
    if CFGetTypeID(value.0) != CFNumberGetTypeID() {
        return None;
    }
    CFNumberGetValue(value.0, NUMBER_F64, &mut number as *mut f64 as *mut c_void);
    Some(number)
}

unsafe fn ax_bool(element: Id, name: &str) -> Option<bool> {
    let value = ax_get(element, name)?;
    if CFGetTypeID(value.0) == CFBooleanGetTypeID() { Some(CFBooleanGetValue(value.0) != 0) } else { None }
}

/// The first element at or under `element` that the test takes, depth first.
unsafe fn ax_find(element: Id, depth: u32, test: &dyn Fn(Id) -> bool) -> Option<Cf> {
    if test(element) {
        return Some(Cf(CFRetain(element)));
    }
    if depth == 0 {
        return None;
    }
    ax_list(element, "AXChildren").iter().find_map(|child| ax_find(child.0, depth - 1, test))
}

/// Every element at or under `element` that the test takes, in reading order.
unsafe fn ax_all(element: Id, depth: u32, test: &dyn Fn(Id) -> bool, found: &mut Vec<Cf>) {
    if test(element) {
        found.push(Cf(CFRetain(element)));
    }
    if depth > 0 {
        for child in ax_list(element, "AXChildren") {
            ax_all(child.0, depth - 1, test, found);
        }
    }
}

unsafe fn ax_role_is(element: Id, role: &str) -> bool {
    ax_text(element, "AXRole").as_deref() == Some(role)
}

/// Do an element's action, "AXPress" for a button. 0 when it took it.
unsafe fn ax_do(element: Id, action: &str) -> i32 {
    let action = Cf(cf_string(action));
    AXUIElementPerformAction(element, action.0)
}

/// The selected run of a text element.
unsafe fn ax_selection(text: Id) -> Option<Range> {
    let (value, mut range) = (ax_get(text, "AXSelectedTextRange")?, Range::default());
    if CFGetTypeID(value.0) != AXValueGetTypeID()
        || AXValueGetValue(value.0, AX_RANGE, &mut range as *mut Range as *mut c_void) == 0
    {
        return None;
    }
    Some(range)
}

/// Where on screen a run of a text element is drawn.
unsafe fn ax_bounds_of(text: Id, range: Range) -> Option<Rect> {
    let (attribute, parameter) = (Cf(cf_string("AXBoundsForRange")),
                                  Cf(AXValueCreate(AX_RANGE, &range as *const Range as *const c_void)));
    let mut value: Id = null_mut();
    if AXUIElementCopyParameterizedAttributeValue(text, attribute.0, parameter.0, &mut value) != 0 || value.is_null() {
        return None;
    }
    let (value, mut frame) = (Cf(value), Rect::default());
    if CFGetTypeID(value.0) != AXValueGetTypeID()
        || AXValueGetValue(value.0, AX_RECT, &mut frame as *mut Rect as *mut c_void) == 0
    {
        return None;
    }
    Some(frame)
}

const SCAN_TIMEOUT: f32 = 2.0; // seconds an app gets to answer one question of the scan
const SCAN_MOST: usize = 4000; // elements read in one window before the scan stops there
const SCAN_DEEP: u32 = 60; // levels of children the scan goes down

/// What the scan reads of every element, in one question to its app.
const READ: [&str; 14] = ["AXRole", "AXSubrole", "AXRoleDescription", "AXTitle", "AXDescription", "AXValue", "AXHelp",
                          "AXPosition", "AXSize", "AXEnabled", "AXSelected", "AXChildren", "AXVisibleRows", "AXHeader"];
// Where each of them is in READ, and so in the answer.
const R_ROLE: isize = 0;
const R_SUBROLE: isize = 1;
const R_ROLE_IN_WORDS: isize = 2;
const R_TITLE: isize = 3;
const R_DESCRIPTION: isize = 4;
const R_VALUE: isize = 5;
const R_HELP: isize = 6;
const R_POSITION: isize = 7;
const R_SIZE: isize = 8;
const R_ENABLED: isize = 9;
const R_SELECTED: isize = 10;
const R_CHILDREN: isize = 11;
const R_VISIBLE_ROWS: isize = 12;
const R_HEADER: isize = 13;

/// The roles that are things to click or type in, whatever else they say.
const CLICKABLE: [&str; 17] = ["AXButton", "AXTextField", "AXTextArea", "AXCheckBox", "AXRadioButton", "AXPopUpButton",
                               "AXMenuButton", "AXComboBox", "AXSlider", "AXLink", "AXIncrementor",
                               "AXDisclosureTriangle", "AXMenuItem", "AXMenuBarItem", "AXColorWell", "AXDateField",
                               "AXTimeField"];
/// Whole areas: not things to click. What is in them is read.
const WHOLE_AREAS: [&str; 17] = ["AXWindow", "AXSheet", "AXDrawer", "AXPopover", "AXMenu", "AXMenuBar", "AXGroup",
                                 "AXScrollArea", "AXSplitGroup", "AXLayoutArea", "AXTabGroup", "AXToolbar", "AXList",
                                 "AXTable", "AXOutline", "AXBrowser", "AXWebArea"];

/// One thing to click or type in, found by the scan.
struct Found {
    /// Its Accessibility role without the AX: "Button", "TextArea".
    kind: String,
    /// Its title, else its description, else its value, else its help, else
    /// the first text it holds (a row of a table).
    name: String,
    /// Where it is, in the points all screens share: the part of it its window shows.
    place: Rect,
    /// The app it belongs to, as the very process that was asked, and the window it is in.
    app: Process,
    window: u32,
    /// The element itself, for `press` and `set_value`.
    element: Cf,
}

/// One window on show on the display.
struct Shown {
    window: Window,
    /// The name of its app, as macOS's list of windows has it. The app is not asked for it.
    app: String,
    /// Its title. Only read for the apps the scan may ask.
    title: String,
    /// Whether it belongs to one of the apps the scan may ask.
    ours: bool,
    /// Whether it is a window its app does not list among its windows: an open
    /// menu, a sheet, the list of a combo box.
    popup: bool,
    /// How many of the scan's elements are in it.
    count: usize,
}

/// What one scan gives back.
struct Scan {
    /// The display's place among the screens, in points.
    bounds: Rect,
    /// The windows on show on it, front to back.
    windows: Vec<Shown>,
    /// What there is to click or type in. Number 1 is the first.
    items: Vec<Found>,
    /// What could not be read, in words.
    notes: Vec<String>,
    /// Whether one of the apps builds its elements only when asked: a later read may find more.
    late: bool,
    /// How long the read took.
    took: Duration,
}

/// A value of an answer as a text. None when it is something else: an
/// attribute the element does not have comes back as an error value.
unsafe fn as_text(value: Id) -> Option<String> {
    if value.is_null() || CFGetTypeID(value) != CFStringGetTypeID() { None } else { Some(rust_string(value)) }
}

/// The same, with a number as its digits: the value of a slider or a check box.
unsafe fn as_words(value: Id) -> Option<String> {
    if value.is_null() || CFGetTypeID(value) != CFNumberGetTypeID() {
        return as_text(value);
    }
    let mut number = 0f64;
    CFNumberGetValue(value, NUMBER_F64, &mut number as *mut f64 as *mut c_void);
    Some(if number.fract() == 0.0 { format!("{number:.0}") } else { format!("{number:.3}") })
}

unsafe fn as_bool(value: Id) -> Option<bool> {
    if value.is_null() || CFGetTypeID(value) != CFBooleanGetTypeID() {
        return None;
    }
    Some(CFBooleanGetValue(value) != 0)
}

/// The elements a value of an answer lists (AXChildren). They stay the
/// answer's own. Empty when the value is no list.
unsafe fn as_elements(value: Id) -> Vec<Id> {
    if value.is_null() || CFGetTypeID(value) != CFArrayGetTypeID() {
        return Vec::new();
    }
    let element = AXUIElementGetTypeID();
    (0..CFArrayGetCount(value)).map(|n| CFArrayGetValueAtIndex(value, n))
        .filter(|&item| !item.is_null() && CFGetTypeID(item) == element).collect()
}

/// Names as macOS takes a list of them: a CFArray of CFStrings.
unsafe fn cf_names(names: &[&str]) -> Cf {
    let texts: Vec<Cf> = names.iter().map(|name| Cf(cf_string(name))).collect();
    let raw: Vec<*const c_void> = texts.iter().map(|text| text.0 as *const c_void).collect();
    Cf(CFArrayCreate(null(), raw.as_ptr(), raw.len() as isize, &ARRAY_OF_OBJECTS))
}

/// The part of one rectangle that lies inside another. Its size is 0 when there is none.
fn cut(a: &Rect, b: &Rect) -> Rect {
    let (left, top) = (a.origin.x.max(b.origin.x), a.origin.y.max(b.origin.y));
    let right = (a.origin.x + a.size.width).min(b.origin.x + b.size.width);
    let bottom = (a.origin.y + a.size.height).min(b.origin.y + b.size.height);
    let size = Size { width: (right - left).max(0.0), height: (bottom - top).max(0.0) };
    Rect { origin: Point { x: left, y: top }, size }
}

/// Whether two rectangles are the same, to the point.
fn same_place(a: &Rect, b: &Rect) -> bool {
    (a.origin.x - b.origin.x).abs() < 1.5 && (a.origin.y - b.origin.y).abs() < 1.5
        && (a.size.width - b.size.width).abs() < 1.5 && (a.size.height - b.size.height).abs() < 1.5
}

/// Whether one rectangle lies inside another, to the point.
fn inside(a: &Rect, b: &Rect) -> bool {
    a.origin.x > b.origin.x - 1.5 && a.origin.y > b.origin.y - 1.5
        && a.origin.x + a.size.width < b.origin.x + b.size.width + 1.5
        && a.origin.y + a.size.height < b.origin.y + b.size.height + 1.5
}

/// Everything in READ of one element, in one question to its app. The
/// answer has one value for each name, an error value where the element has
/// none of that name. The question gives up after SCAN_TIMEOUT, so an app
/// that hangs cannot hang the scan. The time is set on every element: an
/// element does not take it over from its app.
unsafe fn ax_read(element: Id, names: Id) -> Result<Cf, i32> {
    AXUIElementSetMessagingTimeout(element, SCAN_TIMEOUT);
    let mut values: Id = null_mut();
    let error = AXUIElementCopyMultipleAttributeValues(element, names, 0, &mut values);
    if error != 0 || values.is_null() {
        return Err(if error != 0 { error } else { -25200 });
    }
    let values = Cf(values);
    if CFArrayGetCount(values.0) == READ.len() as isize { Ok(values) } else { Err(-25200) }
}

/// The id macOS's window list has for the window an element is in. None
/// when this macOS does not say.
unsafe fn window_id(element: Id) -> Option<u32> {
    let ask = std::mem::transmute::<*mut c_void, WindowOfElement>(private_function("_AXUIElementGetWindow")?);
    let mut id = 0u32;
    if ask(element, &mut id) == 0 && id != 0 { Some(id) } else { None }
}

/// Whether an element takes AXPress.
unsafe fn takes_press(element: Id) -> bool {
    let mut names: Id = null_mut();
    if AXUIElementCopyActionNames(element, &mut names) != 0 || names.is_null() {
        return false;
    }
    let names = Cf(names);
    (0..CFArrayGetCount(names.0)).any(|n| as_text(CFArrayGetValueAtIndex(names.0, n)).as_deref() == Some("AXPress"))
}

/// Whether an element takes the keyboard of its app: whether it can be given the focus.
unsafe fn takes_keyboard(element: Id) -> bool {
    let (focused, mut settable) = (Cf(cf_string("AXFocused")), 0u8);
    AXUIElementIsAttributeSettable(element, focused.0, &mut settable) == 0 && settable != 0
}

/// What the scan calls an element: its title, else its description, else
/// its value, else its help. A window's own buttons have none of the first
/// three, and for help the full screen button has a sentence about zooming:
/// so with `own_kind` an element that is a kind of its own (it has a subrole)
/// is called what macOS calls that kind, "close button", before its help is
/// looked at. One line, at most 100 characters.
unsafe fn name_of(answer: Id, own_kind: bool) -> String {
    let at = |n: isize| CFArrayGetValueAtIndex(answer, n);
    let kind = if own_kind && as_text(at(R_SUBROLE)).is_some() { R_ROLE_IN_WORDS } else { R_HELP };
    let name = [R_TITLE, R_DESCRIPTION, R_VALUE, kind, R_HELP].iter().filter_map(|&n| as_words(at(n)))
        .find(|words| !words.trim().is_empty()).unwrap_or_default();
    let start: String = name.chars().take(400).collect();
    start.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(100).collect()
}

/// The folder of a running app, its .app, as macOS has it: the app is not
/// asked. None when macOS knows no app for the process.
unsafe fn app_folder(pid: i32) -> Option<PathBuf> {
    let app = msg!(Id; class("NSRunningApplication"), "runningApplicationWithProcessIdentifier:", pid => i32);
    if app.is_null() {
        return None;
    }
    let folder = msg!(Id; app, "bundleURL");
    if folder.is_null() { None } else { Some(PathBuf::from(rust_string(msg!(Id; folder, "path")))) }
}

/// Chromium builds its elements only when someone asks for them, so a first
/// read of such an app finds little. Two switches on the app ask for them.
/// AXManualAccessibility is Electron's own and changes nothing else: an
/// ordinary app refuses it (seen: Calculator and TextEdit, error -25205).
/// AXEnhancedUserInterface is the one a screen reader sets. Every app takes
/// it and it changes how AppKit animates windows, so it is only set on an
/// app that is built on Chromium. Gives back whether the app took a switch,
/// and None when it does not answer at all. Seen with Brave: a scan of its
/// new tab found 44 elements, those of the page among them. No Electron app
/// was scanned: `start` refuses them.
unsafe fn wake(pid: i32, app: Id) -> Option<bool> {
    match ax_set(app, "AXManualAccessibility", TRUE) {
        0 => Some(true),
        NOT_ANSWERING => None,
        _ => Some(app_folder(pid).is_some_and(|folder| is_chromium(&folder))
                  && ax_set(app, "AXEnhancedUserInterface", TRUE) == 0),
    }
}

/// One read of a display, while it runs.
struct Reader {
    /// READ, as macOS takes it.
    names: Cf,
    bounds: Rect,
    /// The apps that are asked.
    apps: Vec<Process>,
    windows: Vec<Shown>,
    items: Vec<Found>,
    /// The places taken: one element per place.
    places: HashSet<[i32; 4]>,
    /// The places of the rows taken: a cell or a heading inside one is left out.
    rows: Vec<Rect>,
    /// Elements read in the window at hand.
    read: usize,
    /// The apps that stopped answering.
    stuck: Vec<i32>,
    /// The elements found, above the one at hand, that have no name yet:
    /// the first text under them names them, as it names a row of a table.
    nameless: Vec<usize>,
}

impl Reader {
    /// An open menu, a sheet or the list of a combo box is a window of its
    /// own, in front of the window it belongs to, and what is in it comes up
    /// among the elements of that window. So an element that such a popup of
    /// its app lies over may be in the popup: it is when its frame is the
    /// popup's (seen: the list of a combo box), or when macOS names the popup
    /// as its window (seen: a menu). Gives back the popup, by its place in `windows`.
    unsafe fn own_window(&self, element: Id, frame: &Rect, home: usize) -> Option<usize> {
        let pid = self.windows[home].window.pid;
        let over = |shown: &Shown| shown.popup && shown.window.pid == pid && overlap(&shown.window.frame, frame);
        let in_front = &self.windows[..home];
        if !in_front.iter().any(over) {
            return None;
        }
        if let Some(same) = in_front.iter().position(|shown| over(shown) && same_place(&shown.window.frame, frame)) {
            return Some(same);
        }
        let id = window_id(element)?;
        in_front.iter().position(|shown| over(shown) && shown.window.id == id)
    }

    /// Read one element and what is under it. `home` is the window it is in,
    /// by its place in `windows`, and `clip` the part of that window where
    /// the element can be on show.
    unsafe fn walk(&mut self, element: Id, mut home: usize, mut clip: Rect, depth: u32) {
        let pid = self.windows[home].window.pid;
        if depth > SCAN_DEEP || self.read >= SCAN_MOST || self.stuck.contains(&pid) {
            return;
        }
        let Some(app) = self.apps.iter().copied().find(|app| app.pid == pid) else { return };
        let answer = match ax_read(element, self.names.0) {
            Ok(answer) => answer,
            Err(NOT_ANSWERING) => {
                self.stuck.push(pid);
                return;
            }
            Err(_) => return, // the element went away after its parent listed it
        };
        self.read += 1;
        let at = |n: isize| CFArrayGetValueAtIndex(answer.0, n);
        let role = as_text(at(R_ROLE)).unwrap_or_default();
        let frame = as_frame(at(R_POSITION), at(R_SIZE));
        if depth == 0 {
            self.windows[home].title = as_text(at(R_TITLE)).unwrap_or_default();
        }
        // What is in a popup is cut to the popup, and only what is in front of the popup covers it.
        if let (Some(frame), true) = (&frame, depth > 0) {
            if let Some(own) = self.own_window(element, frame, home) {
                home = own;
                clip = cut(&self.windows[own].window.frame, &self.bounds);
            }
        }
        let place = frame.map(|frame| cut(&frame, &clip));

        if !self.nameless.is_empty() {
            let text = name_of(answer.0, false);
            for &waiting in &self.nameless {
                if !text.is_empty() && self.items[waiting].name.is_empty() {
                    self.items[waiting].name = text.clone();
                }
            }
        }
        let mut waits_for_a_name = false;
        if let Some(place) = place {
            let (x, y) = (place.origin.x + place.size.width / 2.0, place.origin.y + place.size.height / 2.0);
            let key = [place.origin.x.round() as i32, place.origin.y.round() as i32,
                       (place.origin.x + place.size.width).round() as i32,
                       (place.origin.y + place.size.height).round() as i32];
            let on_show = place.size.width >= 4.0 && place.size.height >= 4.0
                && !self.windows[..home].iter().any(|above| holds(&above.window.frame, x, y));
            let enabled = as_bool(at(R_ENABLED)) != Some(false);
            if on_show && enabled && !WHOLE_AREAS.contains(&role.as_str()) && !self.places.contains(&key) {
                let row = ["AXRow", "AXCell"].contains(&role.as_str());
                let selectable = row && as_bool(at(R_SELECTED)).is_some();
                // In a list a row, its cell and a heading in it are one thing to click, given
                // three times at one place (seen: Font Book's side bar, Dictionary). The row stays.
                let in_a_row = ["AXCell", "AXHeading"].contains(&role.as_str())
                    && self.rows.iter().any(|taken| inside(&place, taken));
                // The two questions at the end are only put to what its role did not settle.
                if !in_a_row && (CLICKABLE.contains(&role.as_str()) || selectable || takes_press(element)
                                 || takes_keyboard(element)) {
                    if role == "AXRow" {
                        self.rows.push(place);
                    }
                    self.places.insert(key);
                    self.windows[home].count += 1;
                    // A row is "table row" for macOS, whatever it holds: it is named by what it holds.
                    let name = name_of(answer.0, !row);
                    waits_for_a_name = name.is_empty();
                    self.items.push(Found {
                        kind: role.strip_prefix("AX").unwrap_or(&role).to_string(),
                        name,
                        place,
                        app,
                        window: self.windows[home].window.id,
                        element: Cf(CFRetain(element)),
                    });
                }
            }
        }

        if let (Some(frame), Some(place)) = (frame, place) {
            // Nothing under an element that is wholly outside is on show: a row scrolled away.
            let outside = place.size.width <= 0.0 || place.size.height <= 0.0;
            if outside && frame.size.width >= 1.0 && frame.size.height >= 1.0 {
                return;
            }
            if role == "AXScrollArea" {
                clip = place; // what is scrolled out of it is not on show
            }
        }
        // A table names the rows it shows. The others, thousands in a long list, are not read.
        let mut children = as_elements(at(R_VISIBLE_ROWS));
        if children.is_empty() {
            children = as_elements(at(R_CHILDREN));
        } else {
            let header = at(R_HEADER);
            if !header.is_null() && CFGetTypeID(header) == AXUIElementGetTypeID() {
                children.push(header);
            }
        }
        if waits_for_a_name {
            self.nameless.push(self.items.len() - 1);
        }
        for child in children {
            self.walk(child, home, clip, depth + 1);
        }
        if waits_for_a_name {
            self.nameless.pop();
        }
    }
}

/// One read of a display: the windows on show on it, and what there is to
/// click or type in in the windows of the apps in `apps`.
unsafe fn read_display(bounds: Rect, apps: &[Process]) -> Scan {
    let start = Instant::now();
    // Only the very processes that were started count, and only while they run: macOS
    // gives the id of an ended process to a later one.
    let running: Vec<i32> = apps.iter().filter(|app| alive(app)).map(|app| app.pid).collect();
    // The windows on show: the real ones of any app, and the menus and other popups of ours.
    let mut windows = Vec::new();
    for (window, app, _) in listed_windows(true) {
        let ours = running.contains(&window.pid);
        if real(&window) && overlap(&window.frame, &bounds) && (window.layer == 0 || ours) {
            windows.push(Shown { window, app, title: String::new(), ours, popup: false, count: 0 });
        }
    }
    let mut reader = Reader { names: cf_names(&READ), bounds, apps: apps.to_vec(), windows, items: Vec::new(),
                              places: HashSet::new(), rows: Vec::new(), read: 0, stuck: Vec::new(),
                              nameless: Vec::new() };
    let (mut notes, mut late) = (Vec::new(), false);

    // The windows to read: each app's own list of its windows, matched with macOS's.
    let mut to_read: Vec<(usize, Cf)> = Vec::new();
    let mut answered = Vec::new();
    for pid in apps.iter().map(|app| app.pid) {
        // Only a running app is asked: a process id that is gone answers "cannot complete" at once.
        if !running.contains(&pid)
            || msg!(Id; class("NSRunningApplication"), "runningApplicationWithProcessIdentifier:", pid => i32).is_null()
        {
            notes.push(format!("process {pid} is not a running app: not read"));
            continue;
        }
        let app = ax_app(pid);
        AXUIElementSetMessagingTimeout(app.0, SCAN_TIMEOUT);
        match wake(pid, app.0) {
            Some(took_a_switch) => late |= took_a_switch,
            None => {
                reader.stuck.push(pid);
                continue;
            }
        }
        answered.push(pid);
        for window in ax_list(app.0, "AXWindows") {
            AXUIElementSetMessagingTimeout(window.0, SCAN_TIMEOUT);
            let id = window_id(window.0);
            let frame = if id.is_none() { ax_frame(window.0) } else { None };
            let is_it = |shown: &Shown| shown.window.pid == pid && match (id, &frame) {
                (Some(id), _) => shown.window.id == id,
                (None, Some(frame)) => same_place(&shown.window.frame, frame),
                (None, None) => false,
            };
            if let Some(found) = reader.windows.iter().position(is_it) {
                to_read.push((found, window));
            }
        }
    }
    to_read.sort_by_key(|(home, _)| *home); // front to back, whatever app each belongs to
    for (n, shown) in reader.windows.iter_mut().enumerate() {
        shown.popup = answered.contains(&shown.window.pid) && !to_read.iter().any(|(home, _)| *home == n);
    }
    for (home, window) in &to_read {
        reader.read = 0;
        let clip = cut(&reader.windows[*home].window.frame, &bounds);
        reader.walk(window.0, *home, clip, 0);
        if reader.read >= SCAN_MOST {
            notes.push(format!("{} has more than {SCAN_MOST} elements in one window: the rest was not read",
                               reader.windows[*home].app));
        }
    }
    for &pid in &reader.stuck {
        notes.push(format!("{} did not answer within {SCAN_TIMEOUT} seconds: not read", app_name(pid)));
    }
    Scan { bounds, windows: reader.windows, items: reader.items, notes, late, took: start.elapsed() }
}

/// The agent's scan of a display: what Accessibility finds to click or type
/// in, in the windows on show there, front to back. Only the apps in `apps`
/// are ever asked: the apps this program started. A window of another app is
/// in the list of windows under the name of its app, covers what is behind
/// it, and is not asked.
unsafe fn scan(display: u32, apps: &[Process]) -> Res<Scan> {
    if !displays().contains(&display) {
        return Err(format!("there is no display {display}"));
    }
    if AXIsProcessTrusted() == 0 {
        return Err("the scan reads the apps through Accessibility, and that is not allowed for the app this \
                    runs in (System Settings > Privacy & Security > Accessibility)".to_string());
    }
    if screen_locked() {
        return Err("your screen is locked: Accessibility gives nothing back while it is".to_string());
    }
    let bounds = CGDisplayBounds(display);
    let pool = objc_autoreleasePoolPush(); // a scan leaves nothing behind in a program that runs for hours
    let mut scan = read_display(bounds, apps);
    if scan.late {
        // Chromium (so Electron too) builds its elements only when someone
        // first asks: read until two reads in a row agree.
        for _ in 0..8 {
            sleep(1.5);
            let again = read_display(bounds, apps);
            let same = again.items.len() == scan.items.len();
            scan = again;
            if same {
                break;
            }
        }
    }
    objc_autoreleasePoolPop(pool);
    Ok(scan)
}

/// Print what a scan found: what it could not read, then the numbered list.
fn print_scan(scan: &Scan, indent: &str) {
    for note in &scan.notes {
        println!("{indent}could not read: {note}");
    }
    for (n, item) in scan.items.iter().enumerate() {
        println!("{indent}[{}] {} {}", n + 1, item.kind, quote(&item.name.chars().take(50).collect::<String>()));
    }
}

/// The kinds a press would open a menu of: `press` refuses them. They stay in the scan's list.
const OPENS_A_MENU: [&str; 3] = ["PopUpButton", "MenuButton", "MenuBarItem"];

/// Press one of the scan's elements: Accessibility's AXPress, the
/// counterpart of UI Automation's Invoke and Toggle. No pointer and no event
/// is used, and the app does not come to the front. A pop-up button, a menu
/// button and an entry of a menu bar are not pressed: the press would open
/// their menu, and while a menu of an app that is not in front is open,
/// macOS sends YOUR keyboard to that app (seen for the menu of a right
/// click; a press was not tried, so that no menu was opened). No step of
/// this file opens a menu. A click at the place of such an element would
/// open it: `click_at` does not look at what is there. What takes no press
/// is selected (a row) or given the keyboard of its app (a text): both are
/// read back, since an app can say yes and do nothing. Seen with an app
/// that was stopped: the press gave up after SCAN_TIMEOUT and did not happen
/// later either, when the app went on. Gives back what was done.
unsafe fn press(item: &Found) -> Res<&'static str> {
    if OPENS_A_MENU.contains(&item.kind.as_str()) {
        return Err(format!("{} {} is not pressed: a press opens its menu, and an open menu of an app that is not \
                            in front takes your keyboard (seen for the menu of a right click, not tried for a \
                            press)", item.kind, quote(&item.name)));
    }
    if !alive(&item.app) {
        return Err(format!("the app of {} {} has ended", item.kind, quote(&item.name)));
    }
    let element = item.element.0;
    AXUIElementSetMessagingTimeout(element, SCAN_TIMEOUT);
    expect_window(); // a press can open a window: the keeper looks often now
    let turned_on = |name: &str| ax_set(element, name, TRUE) == 0 && ax_bool(element, name) == Some(true);
    match ax_do(element, "AXPress") {
        0 => Ok("pressed"),
        NOT_ANSWERING => Err(format!("the app of {} {} did not answer the press within {SCAN_TIMEOUT} seconds: \
                                      scan again to see whether it happened", item.kind, quote(&item.name))),
        NO_SUCH_ACTION if turned_on("AXSelected") => Ok("selected"),
        NO_SUCH_ACTION if turned_on("AXFocused") => Ok("given the keyboard of its app"),
        error => Err(format!("{} {} did not take the press (Accessibility error {error})", item.kind,
                             quote(&item.name))),
    }
}

/// Put a text into one of the scan's elements: its AXValue, the counterpart
/// of UI Automation's value pattern. The whole text of a field is replaced,
/// with no typing: the app's autocorrection does not touch it. The caret
/// is then put at the end of the new text, as after typing it, so what is
/// typed next comes after it.
unsafe fn set_value(item: &Found, text: &str) -> Res<()> {
    if !alive(&item.app) {
        return Err(format!("the app of {} {} has ended", item.kind, quote(&item.name)));
    }
    AXUIElementSetMessagingTimeout(item.element.0, SCAN_TIMEOUT);
    let value = Cf(cf_string(text));
    match ax_set(item.element.0, "AXValue", value.0) {
        0 => {
            let end = Range { start: text.encode_utf16().count() as isize, length: 0 };
            let caret = Cf(AXValueCreate(AX_RANGE, &end as *const Range as *const c_void));
            ax_set(item.element.0, "AXSelectedTextRange", caret.0); // an element with no caret refuses it: nothing is lost
            Ok(())
        }
        error => Err(format!("{} {} did not take the text (Accessibility error {error})", item.kind,
                             quote(&item.name))),
    }
}

// ---------------------------------------------------------------- computer use

/// The middle of a rectangle.
fn middle(frame: &Rect) -> (f64, f64) {
    (frame.origin.x + frame.size.width / 2.0, frame.origin.y + frame.size.height / 2.0)
}

/// Where a word of one of the numbered lines starts in a text, in UTF-16 units.
fn word_in_line(text: &str, line: u32, word: &str) -> Option<isize> {
    let start = text.find(&format!("line {line} "))?;
    let at = start + text[start..].find(word)?;
    Some(text[..at].encode_utf16().count() as isize)
}

/// One line of a text, counted from 1.
fn line_of(text: &str, number: usize) -> String {
    text.lines().nth(number - 1).unwrap_or("").to_string()
}

/// How long a text is for Accessibility: in UTF-16 units.
fn units(text: &str) -> isize {
    text.encode_utf16().count() as isize
}

/// The digits of what Calculator shows. It groups them as your region does: "9,123".
fn digits(shown: &str) -> String {
    shown.chars().filter(char::is_ascii_digit).collect()
}

/// A text cut to fit one line of the report.
fn short(text: &str) -> String {
    let flat = text.replace('\n', "\\n");
    let length = flat.chars().count();
    if length <= 150 {
        return flat;
    }
    format!("{}... ({length} characters)", flat.chars().take(120).collect::<String>())
}

/// The text file `lines_file` wrote in this run, when it wrote one.
static LINES_FILE: OnceLock<PathBuf> = OnceLock::new();

/// The text the agent works on in TextEdit: 300 numbered lines, so that it
/// scrolls, written into the system's temp folder. Gives back the file. Its
/// name carries this program's process id: two runs do not share one file.
fn lines_file() -> Res<String> {
    let file = std::env::temp_dir().join(format!("Mac_CUA_lines_{}.txt", std::process::id()));
    let lines: String = (1..=300).map(|n| format!("line {n} alpha beta gamma\n")).collect();
    std::fs::write(&file, lines).map_err(|e| format!("could not write {}: {e}", file.display()))?;
    let _ = LINES_FILE.set(file.clone());
    Ok(file.to_string_lossy().into_owned())
}

/// Take that text file out of the temp folder again. Call it when the run
/// ends, after TextEdit has ended. After kill -9 the file stays. So does
/// its entry in TextEdit's list of recent documents, in every case.
fn remove_lines_file() {
    if let Some(file) = LINES_FILE.get() {
        let _ = std::fs::remove_file(file);
    }
}

/// The first of the scan's elements of that kind in that app whose name is
/// `name`, or the first of that kind when `name` is empty.
fn pick<'a>(items: &'a [Found], pid: i32, kind: &str, name: &str) -> Res<&'a Found> {
    items.iter().find(|item| item.app.pid == pid && item.kind == kind && (name.is_empty() || item.name == name))
        .ok_or_else(|| format!("no {kind} {} in the scan", quote(name)))
}

/// Save the scan's picture: the display with the scan's elements numbered
/// on it, and the agent's mouse where it is. Gives back where the picture is.
unsafe fn save_numbered(display: u32, found: &Scan, name: &str) -> Res<String> {
    let path = picture_path(name)?;
    let numbered = draw_boxes(&capture(display)?, &found.bounds, &found.items)?;
    let with_mouse = mouse_into(&numbered, found.bounds.size.width)?;
    save_png(with_mouse.as_ref().unwrap_or(&numbered), &path)?;
    Ok(path.display().to_string())
}

/// The two apps the agent works on, and what it counts while it does.
struct Desk {
    input: Input,
    calculator: i32,
    textedit: i32,
    /// TextEdit's text, and the bar that says how far it is scrolled.
    text: Cf,
    scroll_bar: Cf,
    steps: u32,
    failed: u32,
    /// How many times the watcher had seen something when the agent began.
    seen_before: u32,
}

impl Desk {
    /// Print one step with what came back. The agent stops when one of its
    /// apps came in your way: when the watcher saw one in front, with your
    /// keyboard, or with a window on your screen. And on Ctrl+C or kill, and
    /// when its live window was closed.
    unsafe fn step(&mut self, what: &str, came_back: String, arrived: bool) -> Res<()> {
        self.steps += 1;
        if !arrived {
            self.failed += 1;
        }
        println!("   {what:<58} -> {}{}", short(&came_back), if arrived { "" } else { "   << DID NOT ARRIVE" });
        // A menu or another popup that a step left open has your keyboard: it is closed at once.
        if self.input.give_keyboard_back()? {
            println!("   (a popup of an app of the agent had your keyboard: closed with Escape)");
        }
        if let Some(why) = stop_asked() {
            return Err(why.to_string());
        }
        if seen_times() > self.seen_before {
            let seen: Vec<String> = SEEN.lock().unwrap().iter().map(|(what, _)| what.clone()).collect();
            return Err(format!("an app of the agent came in your way ({})", seen.join(", ")));
        }
        Ok(())
    }

    /// What Calculator shows: the last text in its windows.
    unsafe fn shows(&self) -> String {
        if self.input.ours(self.calculator).is_err() {
            return String::new(); // it has ended: nothing is asked of that process id
        }
        let (app, mut texts) = (ax_app(self.calculator), Vec::new());
        for window in ax_list(app.0, "AXWindows") {
            ax_all(window.0, 8, &|e| ax_role_is(e, "AXStaticText"), &mut texts);
        }
        texts.iter().filter_map(|text| ax_text(text.0, "AXValue")).filter(|text| !text.is_empty()).last()
            .unwrap_or_default()
    }

    unsafe fn value(&self) -> String {
        ax_text(self.text.0, "AXValue").unwrap_or_default()
    }

    unsafe fn selection(&self) -> Range {
        ax_selection(self.text.0).unwrap_or(Range { start: -1, length: 0 })
    }

    unsafe fn selected(&self) -> String {
        ax_text(self.text.0, "AXSelectedText").unwrap_or_default()
    }

    unsafe fn scrolled(&self) -> f64 {
        ax_number(self.scroll_bar.0, "AXValue").unwrap_or(-1.0)
    }

    /// Where a word of a numbered line is: its start in the text and its place on screen.
    unsafe fn word(&self, line: u32, word: &str) -> Res<(isize, Rect)> {
        let start = word_in_line(&self.value(), line, word).ok_or(format!("line {line} has no {}", quote(word)))?;
        let frame = ax_bounds_of(self.text.0, Range { start, length: units(word) })
            .ok_or("TextEdit did not say where the word is")?;
        Ok((start, frame))
    }

    /// Press one key in TextEdit and give back where the caret or the selection is then.
    unsafe fn key_then(&mut self, keycode: u16, flags: u64) -> Res<Range> {
        self.input.key(self.textedit, keycode, flags)?;
        sleep(0.3);
        Ok(self.selection())
    }

    /// The steps: every kind of input the agent has, each read back from the app.
    unsafe fn act(&mut self, items: &[Found]) -> Res<()> {
        let (calculator, textedit) = (self.calculator, self.textedit);
        let at = |range: Range| match range.length {
            0 => format!("caret at {}", range.start),
            length => format!("selected {length} from {}", range.start),
        };

        // Calculator: a key, left clicks at points, and a press through Accessibility
        self.input.key(calculator, KEY_ESCAPE, 0)?;
        sleep(0.3);
        let shows = self.shows();
        self.step("key Escape in Calculator (key events)", format!("display: {}", quote(&shows)),
                  digits(&shows) == "0")?;
        for (name, wanted) in [("7", "7"), ("8", "78")] {
            let button = pick(items, calculator, "Button", name)?;
            let (x, y) = middle(&button.place);
            let went = self.input.click_at(x, y)?;
            sleep(0.3);
            let shows = self.shows();
            self.step(&format!("left_click {} at {x:.0},{y:.0} (mouse events)", quote(name)),
                      format!("display: {}", quote(&shows)), went.id == button.window && digits(&shows) == wanted)?;
        }
        let did = press(pick(items, calculator, "Button", "9")?)?;
        sleep(0.3);
        let shows = self.shows();
        self.step("left_click '9' (Accessibility, AXPress)", format!("{did}, display: {}", quote(&shows)),
                  digits(&shows) == "789")?;

        // TextEdit: clicks in a text, which is not the app in front either
        let (start, frame) = self.word(3, "beta")?;
        let (x, y) = middle(&frame);
        self.input.click_at(x, y)?;
        sleep(0.3);
        let caret = self.selection();
        self.step(&format!("left_click on 'beta' of line 3 at {x:.0},{y:.0}"),
                  format!("caret at {} (the word is {start} to {})", caret.start, start + 4),
                  caret.length == 0 && caret.start >= start && caret.start <= start + 4)?;

        let (start, frame) = self.word(5, "beta")?;
        let (x, y) = middle(&frame);
        self.input.double_click_at(x, y)?;
        sleep(0.3);
        let selected = self.selected();
        self.step("double_click on 'beta' of line 5", format!("selected: {}", quote(&selected)),
                  selected == "beta" && self.selection() == Range { start, length: 4 })?;

        let (_, frame) = self.word(6, "beta")?;
        let (x, y) = middle(&frame);
        self.input.triple_click_at(x, y)?;
        sleep(0.3);
        let selected = self.selected();
        self.step("triple_click on line 6", format!("selected: {}", quote(&selected)),
                  selected == "line 6 alpha beta gamma\n")?;

        let ((_, from), (_, to)) = (self.word(7, "alpha")?, self.word(7, "gamma")?);
        let (x1, y1, x2, y2) = (from.origin.x + 1.0, middle(&from).1, to.origin.x + to.size.width - 1.0, middle(&to).1);
        self.input.drag(x1, y1, x2, y2)?;
        sleep(0.3);
        let selected = self.selected();
        self.step("left_click_drag from 'alpha' to 'gamma' on line 7", format!("selected: {}", quote(&selected)),
                  selected == "alpha beta gamma")?;

        // typed text, any Unicode, at the caret
        let (_, frame) = self.word(2, "gamma")?;
        let (x, y) = (frame.origin.x + frame.size.width - 0.5, middle(&frame).1);
        self.input.click_at(x, y)?;
        sleep(0.3);
        let typed = " héllo wörld ñ 😀 日本語 ok";
        self.input.type_text(textedit, typed)?;
        sleep(0.5);
        let line = line_of(&self.value(), 2);
        self.step("left_click at the end of line 2, typewrite (key events)", format!("line 2: {}", quote(&line)),
                  line == format!("line 2 alpha beta gamma{typed}"))?;

        // a shortcut with Cmd: as a key, and as a press on the app's own menu
        let (all, key_a) = (units(&self.value()), key_for("A")?);
        let selected = self.key_then(key_a, COMMAND)?;
        self.step("key Cmd+A (key events)", format!("selected {} of {all}", selected.length),
                  selected == Range { start: 0, length: all })?;
        let caret = self.key_then(KEY_UP, COMMAND)?;
        self.step("key Cmd+Up", at(caret), caret == Range::default())?;
        let pressed = self.input.menu_shortcut(textedit, key_a, COMMAND);
        sleep(0.3);
        let selected = self.selection();
        let said = pressed.clone().map(|title| quote(&title)).unwrap_or_else(|e| e);
        self.step("Cmd+A as a press on TextEdit's own menu (Accessibility)",
                  format!("{said}: selected {} of {all}", selected.length),
                  pressed.is_ok() && selected == Range { start: 0, length: all })?;
        let caret = self.key_then(KEY_UP, COMMAND)?;
        self.step("key Cmd+Up", at(caret), caret == Range::default())?;
        // The refusal itself is asked, and nothing is sent: a step must not be able to do
        // the harm it tests for. No step calls key() or menu_shortcut() with such a shortcut.
        let refused = reaches_your_side(key_for("H")?, OPTION | COMMAND);
        self.step("Option+Cmd+H (Hide Others): refused? (asked, not sent)",
                  refused.map_or("NOT refused".to_string(), |why| format!("refused: {why}")), refused.is_some())?;

        // the wheel at a point
        let (_, frame) = self.word(12, "beta")?;
        let (x, y) = middle(&frame);
        let top = self.scrolled();
        self.input.scroll_at(x, y, 5)?;
        sleep(0.5);
        let down = self.scrolled();
        self.step(&format!("scroll down 5 at {x:.0},{y:.0} (wheel events)"),
                  format!("scroll bar: {top:.4} to {down:.4}"), down > top)?;
        self.input.scroll_at(x, y, -5)?;
        sleep(0.5);
        let up = self.scrolled();
        self.step("scroll up 5 (wheel events)", format!("scroll bar: {down:.4} to {up:.4}"), up == top)?;

        // a text set through Accessibility: no typing, so the app's autocorrection does not touch it
        let exact = "Set by the agent through Accessibility: héllo wörld 😀, exactly as given.";
        set_value(pick(items, textedit, "TextArea", "")?, exact)?;
        sleep(0.3);
        let now = self.value();
        self.step("input (Accessibility sets the text)", format!("text: {}", quote(&now)), now == exact)
    }
}

/// The agent's loop on the second display, with no mouse and no keyboard of
/// yours: scan with Accessibility, act with events handed to the apps and
/// through Accessibility, scan again.
unsafe fn computer_use(display: u32) -> Res<()> {
    let apps = started_apps();
    let on_it = |name: &str| {
        apps.iter().find(|app| app.name == name && app.stage == Stage::Shown && alive(&app.process))
            .map(|app| app.process).ok_or(format!("{name} is not on the second display"))
    };
    // the two as the very processes that were started: input and the scan go by id and birth
    let both = [on_it("Calculator")?, on_it("TextEdit")?];
    let (calculator, textedit) = (both[0].pid, both[1].pid);
    sleep(1.0); // both draw in their places

    let found = scan(display, &both)?;
    let titles: Vec<String> = found.windows.iter().filter(|shown| shown.ours && !shown.popup)
        .map(|shown| quote(&shown.title)).collect();
    println!("\n1. Accessibility, asked of the {} apps this program started, sees {} windows: {}", both.len(),
             titles.len(), titles.join(", "));
    println!("2. Scan: {} elements, numbered the way the agent sees them: {}", found.items.len(),
             save_numbered(display, &found, "cu_1_scan.png")?);
    print_scan(&found, "   ");

    println!("3. Act, with no mouse and no keyboard of yours:");
    let field = pick(&found.items, textedit, "TextArea", "")?;
    let vertical = |e: Id| {
        ax_role_is(e, "AXScrollBar") && ax_text(e, "AXOrientation").as_deref() == Some("AXVerticalOrientation")
    };
    let around = ax_get(field.element.0, "AXParent").ok_or("TextEdit's text is in no scroll area")?;
    let scroll_bar = ax_find(around.0, 1, &vertical).ok_or("TextEdit shows no scroll bar")?;
    let mut desk = Desk {
        input: Input::new(display, &both)?,
        calculator,
        textedit,
        text: Cf(CFRetain(field.element.0)),
        scroll_bar,
        steps: 0,
        failed: 0,
        seen_before: seen_times(),
    };
    let acted = desk.act(&found.items);
    if let Err(e) = &acted {
        println!("   stopped: {e}");
    }
    let (steps, failed) = (desk.steps, desk.failed);
    println!("   {} of {steps} steps arrived.", steps - failed);
    if stop_asked().is_some() {
        // no second scan and no second picture: the apps are ended now
        return Err(format!("computer use: it stopped after {steps} steps"));
    }

    let again = scan(display, &both)?;
    println!("4. Scan again: {} elements: {}", again.items.len(), save_numbered(display, &again, "cu_2_after.png")?);
    match (acted, failed) {
        (Ok(()), 0) => Ok(()),
        (Ok(()), _) => Err(format!("computer use: {failed} of its {steps} steps did not arrive")),
        (Err(_), _) => Err(format!("computer use: it stopped after {steps} steps")),
    }
}

// ---------------------------------------------------------------- the scan as a mode of the program (--scan)

/// The agent's scan of the second display: what Accessibility finds to
/// click or type in, in the windows of the apps this program started,
/// numbered on a picture of it.
unsafe fn scan_display(display: u32, png: &str) -> Res<Scan> {
    let apps: Vec<Process> = started_apps().iter().map(|app| app.process).filter(|app| alive(app)).collect();
    let found = scan(display, &apps)?;
    println!("\nScan of the second display: {} elements, read in {:.2} s, numbered on {}", found.items.len(),
             found.took.as_secs_f64(), save_numbered(display, &found, png)?);
    print_scan(&found, "  ");
    Ok(found)
}

/// The same from a scan, with what the scan found in each.
fn scan_rows(scan: &Scan) -> Vec<String> {
    scan.windows.iter().map(|shown| {
        let title = match (shown.popup, shown.ours) {
            (true, _) => "(a popup of its app)",
            (false, true) => shown.title.as_str(),
            (false, false) => "(another app's)",
        };
        let what = if shown.ours { format!("{} elements", shown.count) } else { "not asked".to_string() };
        format!("{:<86} {what}", window_row(&shown.app, title, &shown.window.frame))
    }).collect()
}

// ---------------------------------------------------------------- the tools' orders for --serve

/// What the tools' orders keep between two orders of --serve.
struct Tools {
    /// What sends the clicks and the keys: made by the first order that needs it.
    input: Option<Input>,
    /// The last scan: "set" names one of its elements.
    scanned: Option<Scan>,
    /// The app the last order acted on: typed text goes there.
    target: Option<i32>,
}

impl Tools {
    /// Call it on the main thread: the letters of the keys are read here (see `key_letter`).
    unsafe fn new() -> Tools {
        key_letter(0);
        Tools { input: None, scanned: None, target: None }
    }

    /// One order of --serve that is a tool's, with its answer: "ok" and what was
    /// done, or why not. None for a line that is none of these orders.
///   click <x> <y> <n>    n clicks of the left button (1, 2 or 3; 1 when left
///                        out) at a point, in the points all screens share.
///                        Answer: "ok process <pid> window <id>", the window
///                        the clicks went to. See `served_click`.
///   scan                 what there is to click or type in on it. Answer:
///                        "ok " and one line of JSON. See `served_scan`.
///   type <text>          type a text into the app the last order acted on,
///                        at its caret. The text is the hexadecimal digits
///                        of its UTF-8 bytes. See `served_type`.
///   set <n> <text>       put a text into element n of the last scan, in
///                        place of what is in it. See `served_set`.
    unsafe fn order(&mut self, display: u32, line: &str) -> Option<Res<String>> {
        if let Some(asked) = line.strip_prefix("click ") {
            Some(served_click(display, &mut self.input, &mut self.target, asked))
        } else if line.trim() == "scan" {
            Some(served_scan(display, &mut self.scanned))
        } else if let Some(asked) = line.strip_prefix("type ") {
            Some(served_type(display, &mut self.input, &mut self.target, asked))
        } else if let Some(asked) = line.strip_prefix("set ") {
            Some(served_set(display, &mut self.input, &self.scanned, &mut self.target, asked))
        } else {
            None
        }
    }
}

/// The apps the self-test works on, each with the files it opens: Calculator,
/// and TextEdit with a text of numbered lines. Call it on the main thread:
/// the letters of the keys are read here.
unsafe fn self_test_apps() -> Res<Vec<(String, Vec<String>)>> {
    key_letter(0);
    Ok(vec![("Calculator".to_string(), Vec::new()), ("TextEdit".to_string(), vec![lines_file()?])])
}

/// One "click" order of --serve. `asked` is what follows the word: "<x> <y>"
/// or "<x> <y> <clicks>", the point in the points all screens share.
///
/// The clicks go the way every click of this file goes (`Input::press`): to
/// the app of this program that has a window at the point, by its process
/// id. Your pointer does not move and nothing comes in front. A point with no
/// window of such an app is an error, and nothing is sent.
///
/// The sender is made by the first order, and before every order it is told
/// the apps started so far, also those a later "run" started. After the
/// clicks a popup that took your keyboard is closed with Escape, as after
/// every step of the self-test: `click_at` does not look at what is at the
/// point, so a click on a pop-up button opens its menu.
unsafe fn served_click(display: u32, input: &mut Option<Input>, target: &mut Option<i32>, asked: &str) -> Res<String> {
    let parts: Vec<&str> = asked.split_whitespace().collect();
    let number = |at: usize| parts.get(at).and_then(|part| part.parse::<f64>().ok()).filter(|n| n.is_finite());
    let (Some(x), Some(y), true) = (number(0), number(1), parts.len() == 2 || parts.len() == 3) else {
        return Err("click needs a point, and may have a count: click X Y, or click X Y 2".to_string());
    };
    let clicks = match parts.get(2).map(|count| count.parse::<i64>()) {
        None => 1,
        Some(Ok(count)) if (1..=3).contains(&count) => count,
        Some(_) => return Err("click takes 1, 2 or 3 clicks".to_string()),
    };
    let input = served_input(display, input)?;
    let window = input.press(x, y, clicks)?;
    input.give_keyboard_back()?;
    *target = Some(window.pid);
    Ok(format!("process {} window {}", window.pid, window.id))
}

/// The sender of --serve: made by the first order that needs it, and before
/// every order told the apps started so far, also those a later "run"
/// started. Nothing is ever sent to another process.
unsafe fn served_input(display: u32, input: &mut Option<Input>) -> Res<&mut Input> {
    if input.is_none() {
        *input = Some(Input::new(display, &[])?);
    }
    let Some(sender) = input.as_mut() else { return Err("there is no sender for the order".to_string()) };
    sender.apps = started_apps().iter().map(|app| app.process).collect();
    Ok(sender)
}

/// The text of an order: the hexadecimal digits of its UTF-8 bytes, so that
/// it stays on one line whatever is in it.
fn text_of_hex(digits: &str) -> Res<String> {
    let digits = digits.trim();
    let wrong = || "the text of an order is the hexadecimal digits of its UTF-8 bytes".to_string();
    if !digits.is_ascii() || digits.len() % 2 != 0 {
        return Err(wrong());
    }
    let bytes: Result<Vec<u8>, _> = (0..digits.len()).step_by(2).map(|at| u8::from_str_radix(&digits[at..at + 2], 16)).collect();
    String::from_utf8(bytes.map_err(|_| wrong())?).map_err(|_| wrong())
}

/// One "type" order of --serve: type a text, the way `Input::type_text`
/// does: on key events handed to one app, at its caret, with no keyboard of
/// yours. It goes to the app the last order acted on (the one a click went
/// to, a text was set in, or that was started last). With none of those
/// still running, to the app of the agent's front-most window.
unsafe fn served_type(display: u32, input: &mut Option<Input>, target: &mut Option<i32>, asked: &str) -> Res<String> {
    let text = text_of_hex(asked)?;
    let input = served_input(display, input)?;
    let pid = match *target {
        Some(pid) if input.ours(pid).is_ok() => pid,
        _ => windows_on_screen().into_iter()
            .find(|w| input.knows(w.pid) && w.layer == 0 && !is_menu_bar_piece(w))
            .map(|w| w.pid)
            .ok_or("there is no app on the second display to type into")?,
    };
    input.type_text(pid, &text)?;
    input.give_keyboard_back()?;
    *target = Some(pid);
    Ok(format!("process {pid} characters {}", text.chars().count()))
}

/// One "set" order of --serve: "<n> <text>" puts a text into element n of
/// the last scan, in place of what is in it. The element is clicked first,
/// so its app's keyboard is in it afterwards, as after a person's click.
/// Then the text is set through Accessibility (`set_value`): whole, with no
/// typing. An element that does not take a text that way gets it typed: all
/// that is in it is selected with Cmd+A and the text is typed over it.
unsafe fn served_set(display: u32, input: &mut Option<Input>, scanned: &Option<Scan>, target: &mut Option<i32>,
                     asked: &str) -> Res<String> {
    let asked = asked.trim();
    let (number, digits) = asked.split_once(' ').unwrap_or((asked, ""));
    let Ok(n) = number.parse::<usize>() else {
        return Err("set needs the number of an element of the last scan, then the text".to_string());
    };
    let text = text_of_hex(digits)?;
    let Some(scan) = scanned else { return Err("there is no scan yet: scan first".to_string()) };
    let Some(item) = n.checked_sub(1).and_then(|at| scan.items.get(at)) else {
        return Err(format!("the last scan has no element {n}"));
    };
    let input = served_input(display, input)?;
    let (x, y) = middle(&item.place);
    input.press(x, y, 1)?;
    // The app takes the click first. With no wait the text was set while the click was
    // still on its way: a run of the new text ended up selected, and what was typed next
    // replaced that run (seen in TextEdit, with a text put in place of a longer one).
    sleep(0.15);
    let how = match set_value(item, &text) {
        Ok(()) => "set",
        Err(_) => {
            input.key(item.app.pid, key_for("A")?, COMMAND)?;
            input.type_text(item.app.pid, &text)?;
            "typed"
        }
    };
    input.give_keyboard_back()?;
    *target = Some(item.app.pid);
    Ok(format!("process {} {how}", item.app.pid))
}

/// One "scan" order of --serve: what there is to click or type in on the
/// second display, as one line of JSON for the other program:
///   {"windows": [{"app", "title", "pid", "window", "box", "ours", "popup"}],
///    "elements": [{"n", "kind", "name", "box", "pid", "window"}]}
/// The windows are front to back and the elements are numbered from 1, as
/// `scan` gives them. A box is [x, y, width, height] in the points all
/// screens share, so its middle is a point a "click" order takes. Only the
/// apps this program started are asked, as in every scan of this file.
unsafe fn served_scan(display: u32, kept: &mut Option<Scan>) -> Res<String> {
    let apps: Vec<Process> = started_apps().iter().map(|app| app.process).filter(|app| alive(app)).collect();
    let found = scan(display, &apps)?;
    let boxed = |place: &Rect| {
        format!("[{:.0},{:.0},{:.0},{:.0}]", place.origin.x, place.origin.y, place.size.width, place.size.height)
    };
    let windows: Vec<String> = found.windows.iter().map(|shown| {
        format!("{{\"app\":{},\"title\":{},\"pid\":{},\"window\":{},\"box\":{},\"ours\":{},\"popup\":{}}}",
                json_text(&shown.app), json_text(&shown.title), shown.window.pid, shown.window.id,
                boxed(&shown.window.frame), shown.ours, shown.popup)
    }).collect();
    let elements: Vec<String> = found.items.iter().enumerate().map(|(n, item)| {
        format!("{{\"n\":{},\"kind\":{},\"name\":{},\"box\":{},\"pid\":{},\"window\":{}}}",
                n + 1, json_text(&item.kind), json_text(&item.name), boxed(&item.place), item.app.pid, item.window)
    }).collect();
    let said = format!("{{\"windows\":[{}],\"elements\":[{}]}}", windows.join(","), elements.join(","));
    *kept = Some(found); // "set" names an element of this scan by its number
    Ok(said)
}

/// A text as a JSON string, in its quotes.
fn json_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for letter in text.chars() {
        match letter {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other if (other as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", other as u32)),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}


