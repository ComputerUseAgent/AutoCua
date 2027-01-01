//! mouse_keyboard: Full control's mouse and keyboard on Linux, on the
//! person's own screen. linux/controller/service.py clicks, scrolls and types
//! through it, hotkey/service.py presses its shortcuts through it, and
//! utils/run_recorder.py takes the screen's video from it. It was
//! input_portal.py, and does what that file did, call for call.
//!
//! WHY THE PORTAL. On Wayland a program cannot make input for another
//! program's window: there is no XTest, and every way that needs no root was
//! tried on GNOME 50 (Wayland) and found dead:
//!   - Atspi.generate_mouse_event / generate_keyboard_event answer True and
//!     do nothing: the registry daemon presses through XWayland, which native
//!     Wayland windows never see. Measured: a click on gnome-calculator's "7"
//!     and a typed "8" left its display empty.
//!   - pynput and pyautogui speak X11 and reach only XWayland's windows.
//!   - ydotool and evdev's uinput need root or a udev rule on /dev/uinput.
//! The desktop's RemoteDesktop portal (org.freedesktop.portal.RemoteDesktop)
//! is the one allowed way: the compositor itself moves a pointer and presses
//! keys for us. From version 2 on it remembers: the first session shows
//! GNOME's box ("Share your screen / allow remote interaction"), and the
//! restore token it hands back makes every later session silent. A token
//! works once and a new one comes with every Start, so the file is written
//! again each time.
//!
//! WHERE THE POINTER GOES. NotifyPointerMotionAbsolute places the pointer
//! inside a screencast STREAM, so the session also takes the monitors as
//! ScreenCast sources. The agent never reads the streams (the run recorder
//! does, through pipewire_stream, when Settings -> Recording is on): they
//! give every monitor a node number and a place in logical pixels, and that
//! is what puts the scanner's screen coordinates (logical already, and
//! corrected for the screen's corner) on the right monitor. Without a stream
//! that holds the point, the pointer is pinned to the top left corner with
//! one huge relative move and walked to (x, y) from there.
//!
//! One session for the whole process (get_input). Every call raises
//! PortalInputError with words the person can act on; the controller turns
//! it into the error the agent reads.
//!
//! The desktop is reached through its own libraries (GLib, GIO and GDK 3,
//! the ones the Python file used through PyGObject). They are found by name
//! when the first call needs them: this extension is also loaded by programs
//! that never press a key (the coder, the browser agent), and those do not
//! load them. So the same messages go over the bus as before, in the same
//! order, with the same rests between them. What is Python's own to say (a
//! number of any kind, the token file's errors, what a UUID is) is asked of
//! Python.

use std::ffi::{c_char, c_int, c_uint, c_void, CStr, CString};
use std::ptr::{null, null_mut};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant};

use pyo3::exceptions::{PyAttributeError, PyException, PyRuntimeError, PySystemExit, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyFloat, PyFrozenSet, PyList, PySet};

/// The name this file's log lines go under.
const LOGGER: &str = "AutoCua.linux.controller.tool.mouse_keyboard";
/// The name Python knows this module by (linux/controller/tool/__init__.py).
const MODULE: &str = "AutoCua.linux.controller.tool.mouse_keyboard";

const PORTAL_BUS: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const IFACE_REMOTE_DESKTOP: &str = "org.freedesktop.portal.RemoteDesktop";
const IFACE_SCREENCAST: &str = "org.freedesktop.portal.ScreenCast";
const IFACE_REQUEST: &str = "org.freedesktop.portal.Request";
const IFACE_SESSION: &str = "org.freedesktop.portal.Session";
const IFACE_CLIPBOARD: &str = "org.freedesktop.portal.Clipboard";

/// org.freedesktop.portal.RemoteDesktop.AvailableDeviceTypes bits.
const DEVICE_KEYBOARD: u32 = 1;
const DEVICE_POINTER: u32 = 2;
/// The input devices an agent cannot work without. A session may come back
/// with neither (see build_session): that is a refusal, not a bug.
const DEVICES_NEEDED: u32 = DEVICE_KEYBOARD | DEVICE_POINTER;
/// Said in two places (a new Start, and a restored session that refuses
/// Notify*), so it is kept in one.
const DENIED_MESSAGE: &str = "the desktop granted screen sharing but NO input devices, so AutoCua can \
see the screen and cannot move the pointer or type. In GNOME's Remote \
Desktop dialog, turn ON 'Allow Remote Interaction' before clicking Share. \
Re-run AutoCua to be asked again.";
/// D-Bus errors that mean the session itself is gone, so building a new one
/// is the right answer. Every OTHER error leaves the session alone: a refused
/// call on a LIVE session used to reset it, which sent the next action back
/// through ensure_session and opened the consent box again, once a click,
/// for ever.
const SESSION_GONE_ERRORS: [&str; 5] = [
    "org.freedesktop.DBus.Error.UnknownObject",
    "org.freedesktop.DBus.Error.UnknownMethod",
    "org.freedesktop.DBus.Error.ServiceUnknown",
    "org.freedesktop.DBus.Error.NoReply",
    "org.freedesktop.DBus.Error.Disconnected",
];
/// org.freedesktop.portal.ScreenCast source types and cursor modes.
const SOURCE_MONITOR: u32 = 1;
/// The pointer is painted into the stream (the recorder shows it).
const CURSOR_EMBEDDED: u32 = 2;
/// persist_mode: 0 not kept, 1 while the app runs, 2 until taken back.
const PERSIST_UNTIL_REVOKED: u32 = 2;

/// Linux input event codes (input-event-codes.h): the portal speaks evdev.
const BTN_LEFT: i32 = 0x110;
const BTN_RIGHT: i32 = 0x111;
const BTN_MIDDLE: i32 = 0x112;
const PRESSED: u32 = 1;
const RELEASED: u32 = 0;
const AXIS_VERTICAL: u32 = 0;
const AXIS_HORIZONTAL: u32 = 1;

/// How long the person has to answer the consent box on the first run, in
/// seconds. The restore token makes later sessions come at once, so this
/// only ever bites once.
const CONSENT_TIMEOUT: u32 = 120;
/// How many times a session may be built again without one Notify* going
/// through in between. The consent box is shown at most this many times a
/// process: past it, something refuses every action, and asking again only
/// teaches the person to click Share at a box that will not help. Two, so
/// one real end (the portal started again) still mends itself.
const MAX_REBUILDS: u32 = 2;
/// An ordinary call to the portal (Notify*): the compositor answers at once.
const CALL_TIMEOUT_MS: c_int = 5000;

/// The timing of a click. GNOME's double click time is 400 ms, so two
/// presses 80 ms apart read as a double click.
const BUTTON_HOLD: f64 = 0.06;
const CLICK_GAP: f64 = 0.08;
const KEY_HOLD: f64 = 0.03;
/// Typing pace (seconds from one sign to the next), as on the Mac: a key goes
/// down and up at once, and the apps take the keys in their order.
const TYPE_INTERVAL: f64 = 0.001;
/// How long the compositor may take to say that the text to paste is on the
/// clipboard (SelectionOwnerChanged). It is pasted then, or once this is over.
const CLIPBOARD_TIMEOUT: f64 = 0.15;
/// How long the app in front may take to collect a paste.
const PASTE_TIMEOUT: f64 = 3.0;
/// What the clipboard text is offered as; GTK, Qt and Chromium all ask for
/// the first, older X programs for the rest.
const CLIPBOARD_MIMES: [&str; 5] = ["text/plain;charset=utf-8", "text/plain", "UTF8_STRING", "STRING", "TEXT"];

/// Keysym names (GDK's) for the keys a shortcut can hold.
const MODIFIER_KEYSYMS: [(&str, &str); 11] = [
    ("ctrl", "Control_L"),
    ("control", "Control_L"),
    // A model trained on the Mac says cmd+c for what Linux calls ctrl+c:
    // taking cmd as ctrl gives it the shortcut it meant. The Super key is
    // there by its own name, for the shell's shortcuts.
    ("cmd", "Control_L"),
    ("command", "Control_L"),
    ("shift", "Shift_L"),
    ("alt", "Alt_L"),
    ("option", "Alt_L"),
    ("opt", "Alt_L"),
    ("super", "Super_L"),
    ("win", "Super_L"),
    ("meta", "Super_L"),
];
/// Keys that are no sign, by the names the agent writes, to X keysym names.
/// f1 to f24 come after them (named_keysym).
const NAMED_KEYSYMS: [(&str, &str); 22] = [
    ("return", "Return"),
    ("enter", "Return"),
    ("tab", "Tab"),
    ("space", "space"),
    ("backspace", "BackSpace"),
    ("delete", "Delete"),
    ("del", "Delete"),
    ("escape", "Escape"),
    ("esc", "Escape"),
    ("up", "Up"),
    ("down", "Down"),
    ("left", "Left"),
    ("right", "Right"),
    ("home", "Home"),
    ("end", "End"),
    ("pageup", "Page_Up"),
    ("pagedown", "Page_Down"),
    ("insert", "Insert"),
    ("menu", "Menu"),
    ("printscreen", "Print"),
    ("capslock", "Caps_Lock"),
    ("numlock", "Num_Lock"),
];
/// GDK's answer for a key name it does not know (GDK_KEY_VoidSymbol).
const VOID_SYMBOL: c_uint = 0xff_ffff;
/// The longest one piece of the wait for a paste to be collected: between
/// two pieces Python looks for Ctrl+C, so it ends that wait as it did.
const PIECE: Duration = Duration::from_millis(10);

pyo3::create_exception!(
    mouse_keyboard,
    PortalInputError,
    PyRuntimeError,
    "The portal could not do it: the message says what the person must do."
);

fn refused(why: impl Into<String>) -> PyErr {
    PortalInputError::new_err(why.into())
}

/// A lock's hold, also when a thread died with it.
fn locked<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn log(py: Python<'_>, level: &str, line: &str) -> PyResult<()> {
    py.import("logging")?.call_method1("getLogger", (LOGGER,))?.call_method1(level, (line,))?;
    Ok(())
}

/// What Python's str() says of an error.
fn words(py: Python<'_>, error: &PyErr) -> PyResult<String> {
    Ok(error.value(py).str()?.to_string_lossy().into_owned())
}

/// Python's `except Exception`: Ctrl+C and the like are not caught by it.
fn ordinary(py: Python<'_>, error: &PyErr) -> bool {
    error.is_instance_of::<PyException>(py)
}

/// A rest, as Python's time.sleep and by its own steps: until a moment on
/// the clock that never jumps, Python free meanwhile. A signal ends the
/// sleep at once; Python then hears it (Ctrl+C raises here), and the rest
/// goes on when it raised nothing.
fn rest(py: Python<'_>, seconds: f64) -> PyResult<()> {
    let nanoseconds = if seconds > 0.0 && seconds.is_finite() { (seconds * 1e9).ceil() as i64 } else { 0 };
    let mut end: libc::timespec = unsafe { std::mem::zeroed() };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut end) };
    let whole = end.tv_nsec as i64 + nanoseconds;
    end.tv_sec += (whole / 1_000_000_000) as libc::time_t;
    end.tv_nsec = (whole % 1_000_000_000) as _;
    loop {
        let ended = py.detach(|| unsafe { libc::clock_nanosleep(libc::CLOCK_MONOTONIC, libc::TIMER_ABSTIME, &end, null_mut()) });
        if ended != libc::EINTR {
            return Ok(());
        }
        py.check_signals()?;
    }
}

/// An argument the caller may leave out, kept as Python gave it.
enum Given<'py> {
    Value(Bound<'py, PyAny>),
    Missing,
}

impl<'a, 'py> FromPyObject<'a, 'py> for Given<'py> {
    type Error = PyErr;

    fn extract(given: Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        Ok(Given::Value(given.to_owned()))
    }
}

impl<'py> Given<'py> {
    /// Python's truth of it, or `missing` when it was left out.
    fn truth(&self, missing: bool) -> PyResult<bool> {
        match self {
            Given::Value(value) => value.is_truthy(),
            Given::Missing => Ok(missing),
        }
    }

    /// It, or the whole number `missing` when it was left out.
    fn or_number(self, py: Python<'py>, missing: i32) -> PyResult<Bound<'py, PyAny>> {
        match self {
            Given::Value(value) => Ok(value),
            Given::Missing => Ok(missing.into_pyobject(py)?.into_any()),
        }
    }
}

/// Python's int() of a number of any kind, as 32 bits (what the portal takes).
fn whole32(py: Python<'_>, number: &Bound<'_, PyAny>) -> PyResult<i32> {
    match number.extract::<i32>() {
        Ok(whole) => Ok(whole),
        Err(_) => py.import("builtins")?.getattr("int")?.call1((number,))?.extract::<i32>(),
    }
}

/// The signs of a Python text as numbers (ord of each), a half sign too.
fn code_points(text: &Bound<'_, PyAny>) -> PyResult<Vec<u32>> {
    let bytes: Vec<u8> = text.call_method1("encode", ("utf-32-le", "surrogatepass"))?.extract()?;
    Ok(bytes.chunks_exact(4).map(|sign| u32::from_le_bytes([sign[0], sign[1], sign[2], sign[3]])).collect())
}

/// A text for C: up to its first zero byte.
fn c(text: &str) -> CString {
    let end = text.find('\0').unwrap_or(text.len());
    CString::new(&text[..end]).unwrap_or_default()
}

// ---------------------------------------------------------------- the desktop's libraries

type Ptr = *mut c_void;
type Text = *const c_char;

/// GLib's error, as its C struct.
#[repr(C)]
struct RawError {
    domain: u32,
    code: c_int,
    message: Text,
}

type SignalFn = unsafe extern "C" fn(Ptr, Text, Text, Text, Text, Ptr, Ptr);
type SourceFn = unsafe extern "C" fn(Ptr) -> c_int;
type FreeFn = unsafe extern "C" fn(Ptr);

macro_rules! desktop_calls {
    ($($library:literal { $(fn $name:ident($($kind:ty),*) $(-> $gives:ty)?;)* })*) => {
        /// The functions of the desktop's libraries this file calls.
        struct Calls {
            $($($name: unsafe extern "C" fn($($kind),*) $(-> $gives)?,)*)*
        }

        impl Calls {
            /// Each of them, found by its name in its library.
            unsafe fn find() -> Result<Calls, String> {
                Ok(Calls {
                    $($($name: {
                        let found = function($library, concat!(stringify!($name), "\0"))?;
                        std::mem::transmute::<Ptr, unsafe extern "C" fn($($kind),*) $(-> $gives)?>(found)
                    },)*)*
                })
            }
        }
    };
}

desktop_calls! {
    "libglib-2.0.so.0\0" {
        fn g_free(Ptr);
        fn g_error_free(*mut RawError);
        fn g_quark_to_string(u32) -> Text;
        fn g_variant_new_string(Text) -> Ptr;
        fn g_variant_new_object_path(Text) -> Ptr;
        fn g_variant_is_object_path(Text) -> c_int;
        fn g_variant_new_uint32(u32) -> Ptr;
        fn g_variant_new_int32(i32) -> Ptr;
        fn g_variant_new_double(f64) -> Ptr;
        fn g_variant_new_boolean(c_int) -> Ptr;
        fn g_variant_new_variant(Ptr) -> Ptr;
        fn g_variant_new_strv(*const Text, isize) -> Ptr;
        fn g_variant_new_tuple(*const Ptr, usize) -> Ptr;
        fn g_variant_new_dict_entry(Ptr, Ptr) -> Ptr;
        fn g_variant_builder_new(Text) -> Ptr;
        fn g_variant_builder_add_value(Ptr, Ptr);
        fn g_variant_builder_end(Ptr) -> Ptr;
        fn g_variant_builder_unref(Ptr);
        fn g_variant_ref(Ptr) -> Ptr;
        fn g_variant_ref_sink(Ptr) -> Ptr;
        fn g_variant_unref(Ptr);
        fn g_variant_get_child_value(Ptr, usize) -> Ptr;
        fn g_variant_n_children(Ptr) -> usize;
        fn g_variant_lookup_value(Ptr, Text, Text) -> Ptr;
        fn g_variant_classify(Ptr) -> c_int;
        fn g_variant_get_type_string(Ptr) -> Text;
        fn g_variant_get_boolean(Ptr) -> c_int;
        fn g_variant_get_byte(Ptr) -> u8;
        fn g_variant_get_int16(Ptr) -> i16;
        fn g_variant_get_uint16(Ptr) -> u16;
        fn g_variant_get_int32(Ptr) -> i32;
        fn g_variant_get_uint32(Ptr) -> u32;
        fn g_variant_get_int64(Ptr) -> i64;
        fn g_variant_get_uint64(Ptr) -> u64;
        fn g_variant_get_handle(Ptr) -> i32;
        fn g_variant_get_double(Ptr) -> f64;
        fn g_variant_get_string(Ptr, *mut usize) -> Text;
        fn g_main_context_new() -> Ptr;
        fn g_main_context_unref(Ptr);
        fn g_main_context_push_thread_default(Ptr);
        fn g_main_context_pop_thread_default(Ptr);
        fn g_main_context_iteration(Ptr, c_int) -> c_int;
        fn g_main_loop_new(Ptr, c_int) -> Ptr;
        fn g_main_loop_run(Ptr);
        fn g_main_loop_quit(Ptr);
        fn g_main_loop_unref(Ptr);
        fn g_timeout_source_new(c_uint) -> Ptr;
        fn g_source_set_callback(Ptr, SourceFn, Ptr, Option<FreeFn>);
        fn g_source_attach(Ptr, Ptr) -> c_uint;
        fn g_source_destroy(Ptr);
        fn g_source_unref(Ptr);
    }
    "libgobject-2.0.so.0\0" {
        fn g_object_unref(Ptr);
    }
    "libgio-2.0.so.0\0" {
        fn g_bus_get_sync(c_int, Ptr, *mut *mut RawError) -> Ptr;
        fn g_dbus_connection_call_sync(Ptr, Text, Text, Text, Text, Ptr, Text, c_int, c_int, Ptr, *mut *mut RawError) -> Ptr;
        fn g_dbus_connection_call_with_unix_fd_list_sync(Ptr, Text, Text, Text, Text, Ptr, Text, c_int, c_int, Ptr, *mut Ptr, Ptr, *mut *mut RawError) -> Ptr;
        fn g_dbus_connection_get_unique_name(Ptr) -> Text;
        fn g_dbus_connection_signal_subscribe(Ptr, Text, Text, Text, Text, Text, c_int, SignalFn, Ptr, Option<FreeFn>) -> c_uint;
        fn g_dbus_connection_signal_unsubscribe(Ptr, c_uint);
        fn g_dbus_error_get_remote_error(*const RawError) -> *mut c_char;
        fn g_unix_fd_list_get(Ptr, c_int, *mut *mut RawError) -> c_int;
    }
    "libgdk-3.so.0\0" {
        fn gdk_keyval_from_name(Text) -> c_uint;
        fn gdk_unicode_to_keyval(u32) -> c_uint;
    }
}

/// One function of one library, by name (both end in a zero byte).
unsafe fn function(library: &str, name: &str) -> Result<Ptr, String> {
    let said = |what: &str| what.trim_end_matches('\0').to_string();
    let opened = libc::dlopen(library.as_ptr().cast(), libc::RTLD_LAZY);
    if opened.is_null() {
        return Err(format!("{} is not on this system", said(library)));
    }
    let found = libc::dlsym(opened, name.as_ptr().cast());
    if found.is_null() {
        return Err(format!("{} has no {}", said(library), said(name)));
    }
    Ok(found)
}

static CALLS: OnceLock<Result<Calls, String>> = OnceLock::new();

/// The desktop's functions, loaded by the first call that needs them.
fn calls() -> PyResult<&'static Calls> {
    match CALLS.get_or_init(|| unsafe { Calls::find() }) {
        Ok(calls) => Ok(calls),
        Err(why) => Err(refused(format!("the desktop's own libraries (GLib, GIO, GDK 3) could not be loaded: {why}"))),
    }
}

/// The same, for code that only runs once they are loaded.
fn loaded() -> Option<&'static Calls> {
    match CALLS.get() {
        Some(Ok(calls)) => Some(calls),
        _ => None,
    }
}

/// One value of the bus (a GVariant) that this code holds.
struct Value(Ptr);

// A GVariant never changes once made, and its count is safe from any thread.
unsafe impl Send for Value {}
unsafe impl Sync for Value {}

impl Drop for Value {
    fn drop(&mut self) {
        if let (false, Some(g)) = (self.0.is_null(), loaded()) {
            unsafe { (g.g_variant_unref)(self.0) }
        }
    }
}

// The makers below give values that belong to nobody yet (floating): each is
// handed on at once, to `tuple` or to another maker, which takes it over.
impl Calls {
    unsafe fn string(&self, text: &str) -> Ptr {
        (self.g_variant_new_string)(c(text).as_ptr())
    }

    unsafe fn path(&self, text: &str) -> Ptr {
        (self.g_variant_new_object_path)(c(text).as_ptr())
    }

    unsafe fn strings(&self, texts: &[&str]) -> Ptr {
        let kept: Vec<CString> = texts.iter().map(|text| c(text)).collect();
        let places: Vec<Text> = kept.iter().map(|text| text.as_ptr()).collect();
        (self.g_variant_new_strv)(places.as_ptr(), places.len() as isize)
    }

    /// An a{sv}, its keys in the order given.
    unsafe fn dict(&self, entries: &[(&str, Ptr)]) -> Ptr {
        let builder = (self.g_variant_builder_new)(c"a{sv}".as_ptr());
        for (key, value) in entries {
            let entry = (self.g_variant_new_dict_entry)(self.string(key), (self.g_variant_new_variant)(*value));
            (self.g_variant_builder_add_value)(builder, entry);
        }
        let made = (self.g_variant_builder_end)(builder);
        (self.g_variant_builder_unref)(builder);
        made
    }

    /// The arguments of one call.
    unsafe fn tuple(&self, parts: &[Ptr]) -> Value {
        Value((self.g_variant_ref_sink)((self.g_variant_new_tuple)(parts.as_ptr(), parts.len())))
    }

    fn is_path(&self, text: &str) -> bool {
        unsafe { (self.g_variant_is_object_path)(c(text).as_ptr()) != 0 }
    }
}

impl Value {
    /// Its kind, as the letter of its type ('u', 's', 'a', '(' ...).
    fn kind(&self) -> u8 {
        loaded().map_or(0, |g| unsafe { (g.g_variant_classify)(self.0) as u8 })
    }

    fn type_text(&self) -> String {
        loaded().map_or(String::new(), |g| unsafe { CStr::from_ptr((g.g_variant_get_type_string)(self.0)).to_string_lossy().into_owned() })
    }

    /// How many values it holds (a list, a tuple).
    fn count(&self) -> usize {
        match (self.kind(), loaded()) {
            (b'a' | b'(' | b'{' | b'v' | b'm', Some(g)) => unsafe { (g.g_variant_n_children)(self.0) },
            _ => 0,
        }
    }

    fn part(&self, at: usize) -> Option<Value> {
        let g = loaded()?;
        (at < self.count()).then(|| Value(unsafe { (g.g_variant_get_child_value)(self.0, at) }))
    }

    /// The value under a key of an a{sv}, taken out of its variant.
    fn find(&self, key: &str) -> Option<Value> {
        let g = loaded()?;
        let kind = self.type_text();
        if !kind.starts_with("a{s") && !kind.starts_with("a{o") {
            return None;
        }
        let found = unsafe { (g.g_variant_lookup_value)(self.0, c(key).as_ptr(), null()) };
        (!found.is_null()).then_some(Value(found))
    }

    fn text(&self) -> Option<String> {
        let g = loaded()?;
        matches!(self.kind(), b's' | b'o' | b'g')
            .then(|| unsafe { CStr::from_ptr((g.g_variant_get_string)(self.0, null_mut())).to_string_lossy().into_owned() })
    }

    fn number(&self) -> Option<f64> {
        let g = loaded()?;
        unsafe {
            Some(match self.kind() {
                b'b' => ((g.g_variant_get_boolean)(self.0) != 0) as u8 as f64,
                b'y' => (g.g_variant_get_byte)(self.0) as f64,
                b'n' => (g.g_variant_get_int16)(self.0) as f64,
                b'q' => (g.g_variant_get_uint16)(self.0) as f64,
                b'i' => (g.g_variant_get_int32)(self.0) as f64,
                b'u' => (g.g_variant_get_uint32)(self.0) as f64,
                b'x' => (g.g_variant_get_int64)(self.0) as f64,
                b't' => (g.g_variant_get_uint64)(self.0) as f64,
                b'h' => (g.g_variant_get_handle)(self.0) as f64,
                b'd' => (g.g_variant_get_double)(self.0),
                _ => return None,
            })
        }
    }

    /// Python's int() of it.
    fn whole(&self) -> Option<i64> {
        self.number().map(|number| number.trunc() as i64)
    }

    /// Python's truth of it.
    fn is_true(&self) -> bool {
        match self.kind() {
            b's' | b'o' | b'g' => self.text().is_some_and(|text| !text.is_empty()),
            b'a' | b'(' | b'{' => self.count() > 0,
            _ => self.number().is_none_or(|number| number != 0.0),
        }
    }
}

/// What a failed call said (GLib's error, copied).
struct Failure {
    domain: String,
    code: c_int,
    message: String,
    /// The D-Bus name of the error when the other side sent it, else empty.
    remote: String,
}

impl Failure {
    unsafe fn take(g: &Calls, raw: *mut RawError) -> Failure {
        if raw.is_null() {
            return Failure { domain: "pygi-error".into(), code: 0, message: "unknown error".into(), remote: String::new() };
        }
        let text = |at: Text| if at.is_null() { String::new() } else { CStr::from_ptr(at).to_string_lossy().into_owned() };
        let named = (g.g_dbus_error_get_remote_error)(raw);
        let remote = text(named);
        if !named.is_null() {
            (g.g_free)(named.cast());
        }
        let failure = Failure { domain: text((g.g_quark_to_string)((*raw).domain)), code: (*raw).code, message: text((*raw).message), remote };
        (g.g_error_free)(raw);
        failure
    }

    /// As Python's str() of the GLib.Error it was.
    fn words(&self) -> String {
        format!("{}: {} ({})", self.domain, self.message, self.code)
    }

    /// The GLib.Error the Python file let through at this place.
    fn raise(&self, py: Python<'_>) -> PyErr {
        let made = py
            .import("AutoCua.linux.tree.element")
            .and_then(|element| element.getattr("GLib"))
            .and_then(|glib| glib.getattr("Error"))
            .and_then(|error| error.call1((self.message.as_str(), self.domain.as_str(), self.code)));
        match made {
            Ok(error) => PyErr::from_value(error),
            Err(_) => PyRuntimeError::new_err(self.words()),
        }
    }
}

/// The session bus: the one connection the whole process shares.
#[derive(Clone, Copy)]
struct Bus(Ptr);

// GIO's connection is made to be called from any thread.
unsafe impl Send for Bus {}
unsafe impl Sync for Bus {}

/// The file handles that came with an answer.
struct Handles(Ptr);

unsafe impl Send for Handles {}

impl Drop for Handles {
    fn drop(&mut self) {
        if let (false, Some(g)) = (self.0.is_null(), loaded()) {
            unsafe { (g.g_object_unref)(self.0) }
        }
    }
}

impl Handles {
    /// The handle the answer names: ours to close. `None` in the error when
    /// no handle came at all.
    fn get(&self, g: &Calls, answer: &Value) -> Result<c_int, Option<Failure>> {
        if self.0.is_null() {
            return Err(None);
        }
        let at = answer.part(0).and_then(|first| first.whole()).unwrap_or(0) as c_int;
        unsafe {
            let mut error = null_mut();
            let handle = (g.g_unix_fd_list_get)(self.0, at, &mut error);
            if handle < 0 {
                return Err(Some(Failure::take(g, error)));
            }
            Ok(handle)
        }
    }
}

impl Bus {
    unsafe fn session(g: &Calls) -> Result<Bus, Failure> {
        let mut error = null_mut();
        let bus = (g.g_bus_get_sync)(2, null_mut(), &mut error);
        if bus.is_null() {
            return Err(Failure::take(g, error));
        }
        Ok(Bus(bus))
    }

    /// Our own name on the bus (":1.42").
    unsafe fn name(self, g: &Calls) -> String {
        let name = (g.g_dbus_connection_get_unique_name)(self.0);
        if name.is_null() {
            return String::new();
        }
        CStr::from_ptr(name).to_string_lossy().into_owned()
    }

    /// One call and its answer. `wait` is in milliseconds, -1 the bus's own.
    #[allow(clippy::too_many_arguments)]
    unsafe fn call(self, g: &Calls, name: &str, path: &str, interface: &str, method: &str, with: Option<&Value>,
                   answer: Option<&CStr>, wait: c_int) -> Result<Value, Failure> {
        let mut error = null_mut();
        let got = (g.g_dbus_connection_call_sync)(
            self.0, c(name).as_ptr(), c(path).as_ptr(), c(interface).as_ptr(), c(method).as_ptr(),
            with.map_or(null_mut(), |with| with.0), answer.map_or(null(), CStr::as_ptr), 0, wait, null_mut(), &mut error);
        if got.is_null() {
            return Err(Failure::take(g, error));
        }
        Ok(Value(got))
    }

    /// The same, for an answer that brings file handles.
    unsafe fn call_for_handles(self, g: &Calls, name: &str, path: &str, interface: &str, method: &str, with: &Value,
                               answer: &CStr, wait: c_int) -> Result<(Value, Handles), Failure> {
        let mut error = null_mut();
        let mut handles = null_mut();
        let got = (g.g_dbus_connection_call_with_unix_fd_list_sync)(
            self.0, c(name).as_ptr(), c(path).as_ptr(), c(interface).as_ptr(), c(method).as_ptr(), with.0,
            answer.as_ptr(), 0, wait, null_mut(), &mut handles, null_mut(), &mut error);
        if got.is_null() {
            return Err(Failure::take(g, error));
        }
        Ok((Value(got), Handles(handles)))
    }

    unsafe fn listen(self, g: &Calls, interface: &str, signal: &str, path: &str, heard: SignalFn, data: Ptr,
                     free: Option<FreeFn>) -> c_uint {
        (g.g_dbus_connection_signal_subscribe)(
            self.0, c(PORTAL_BUS).as_ptr(), c(interface).as_ptr(), c(signal).as_ptr(), c(path).as_ptr(), null(), 0,
            heard, data, free)
    }
}

// ---------------------------------------------------------------- a request and its answer

/// A GLib main loop, for the thread that waits and the one that ends it.
struct Loop(Ptr);

unsafe impl Send for Loop {}
unsafe impl Sync for Loop {}

#[derive(Default)]
struct Answer {
    code: Option<u32>,
    results: Option<Value>,
    /// The time ran out.
    late: bool,
}

/// One request that waits for its Response.
struct Waiting {
    answer: Mutex<Answer>,
    main_loop: Loop,
}

/// How a request ended.
enum Ended {
    /// The call itself failed: no portal, or one without this interface.
    Unavailable(String),
    Interrupted(PyErr),
    /// No Response within the time.
    Silent,
    Answered(u32, Option<Value>),
}

/// The Response signal: (code, results).
unsafe extern "C" fn on_response(_bus: Ptr, _sender: Text, _path: Text, _interface: Text, _signal: Text, said: Ptr,
                                 data: Ptr) {
    let Some(g) = loaded() else { return };
    let waiting = &*(data as *const Waiting);
    let said = Value((g.g_variant_ref)(said));
    if said.kind() != b'(' || said.count() != 2 {
        return;
    }
    {
        let mut answer = locked(&waiting.answer);
        answer.code = Some(said.part(0).and_then(|code| code.whole()).map_or(u32::MAX, |code| code as u32));
        answer.results = said.part(1);
    }
    (g.g_main_loop_quit)(waiting.main_loop.0);
}

unsafe extern "C" fn free_waiting(data: Ptr) {
    drop(Arc::from_raw(data as *const Waiting));
}

unsafe extern "C" fn on_deadline(data: Ptr) -> c_int {
    let waiting = &*(data as *const Waiting);
    locked(&waiting.answer).late = true;
    if let Some(g) = loaded() {
        (g.g_main_loop_quit)(waiting.main_loop.0);
    }
    0
}

/// Call a portal method that answers through a Request, and wait for its
/// Response. It runs on a main context of its OWN, so it can never end the
/// scanner's screenshot loop on the default one, or be ended by it.
///
/// A Ctrl+C that comes during the wait is heard when the wait is over (the
/// box answered, or the time out), not before: so it was with the Python
/// file, whose loop on a context of its own did not see the signal either.
unsafe fn ask(g: &Calls, bus: Bus, interface: &str, method: &str, with: &Value, request_path: &str, seconds: u32) -> Ended {
    let context = (g.g_main_context_new)();
    (g.g_main_context_push_thread_default)(context);
    let main_loop = (g.g_main_loop_new)(context, 0);
    let waiting = Arc::new(Waiting { answer: Mutex::new(Answer::default()), main_loop: Loop(main_loop) });
    let listen = |path: &str| {
        bus.listen(g, IFACE_REQUEST, "Response", path, on_response, Arc::into_raw(waiting.clone()) as Ptr, Some(free_waiting))
    };
    let heard = listen(request_path);
    let ended = match bus.call(g, PORTAL_BUS, PORTAL_PATH, interface, method, Some(with), Some(c"(o)"), -1) {
        // No portal on this desktop, or an interface it lacks: the same
        // "cannot press" answer as a refusal, so the controller's AT-SPI way
        // still gets its turn.
        Err(failure) => Ended::Unavailable(failure.message),
        Ok(reply) => {
            let handle = reply.part(0).and_then(|handle| handle.text()).unwrap_or_default();
            // Portals before 0.9 name the request themselves: that path is
            // listened to as well, not waited on a signal that never comes.
            let also = (handle != request_path).then(|| listen(&handle));
            let deadline = (g.g_timeout_source_new)(seconds.saturating_mul(1000));
            (g.g_source_set_callback)(deadline, on_deadline, Arc::as_ptr(&waiting) as Ptr, None);
            (g.g_source_attach)(deadline, context);
            (g.g_main_loop_run)(main_loop);
            (g.g_source_destroy)(deadline);
            (g.g_source_unref)(deadline);
            if let Some(also) = also {
                (g.g_dbus_connection_signal_unsubscribe)(bus.0, also);
            }
            let interrupted = Python::try_attach(|py| py.check_signals()).and_then(Result::err);
            let (late, code, results) = {
                let mut answer = locked(&waiting.answer);
                (answer.late, answer.code, answer.results.take())
            };
            match (interrupted, code) {
                (Some(error), _) => Ended::Interrupted(error),
                (None, Some(code)) => Ended::Answered(code, results),
                (None, None) => {
                    if late {
                        // The request is taken back, so the consent box does
                        // not outlive the try (it may be gone already).
                        let _ = bus.call(g, PORTAL_BUS, &handle, IFACE_REQUEST, "Close", None, None, CALL_TIMEOUT_MS);
                    }
                    Ended::Silent
                }
            }
        }
    };
    (g.g_dbus_connection_signal_unsubscribe)(bus.0, heard);
    // What the listeners leave to tidy up waits in this context: it runs
    // now, so nothing of them stays behind.
    for _ in 0..64 {
        if (g.g_main_context_iteration)(context, 0) == 0 {
            break;
        }
    }
    (g.g_main_context_pop_thread_default)(context);
    (g.g_main_loop_unref)(main_loop);
    (g.g_main_context_unref)(context);
    ended
}

// ---------------------------------------------------------------- the lock, the clipboard

/// Python's RLock: the thread that holds it may take it again.
struct Reentrant {
    holder: Mutex<(Option<ThreadId>, usize)>,
    freed: Condvar,
}

struct Held<'a>(&'a Reentrant);

impl Reentrant {
    const fn new() -> Reentrant {
        Reentrant { holder: Mutex::new((None, 0)), freed: Condvar::new() }
    }

    /// Python is free while another thread holds it (that thread may need
    /// Python to finish).
    fn enter(&self, py: Python<'_>) -> Held<'_> {
        let me = thread::current().id();
        {
            let mut holder = locked(&self.holder);
            if holder.0.is_none() || holder.0 == Some(me) {
                *holder = (Some(me), holder.1 + 1);
                return Held(self);
            }
        }
        py.detach(|| {
            let mut holder = locked(&self.holder);
            while holder.0.is_some() {
                holder = self.freed.wait(holder).unwrap_or_else(|poisoned| poisoned.into_inner());
            }
            *holder = (Some(me), 1);
        });
        Held(self)
    }
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        let mut holder = locked(&self.0.holder);
        holder.1 = holder.1.saturating_sub(1);
        if holder.1 == 0 {
            holder.0 = None;
            self.0.freed.notify_one();
        }
    }
}

/// Python's threading.Event.
#[derive(Default)]
struct Flag {
    up: Mutex<bool>,
    changed: Condvar,
}

impl Flag {
    fn set(&self) {
        *locked(&self.up) = true;
        self.changed.notify_all();
    }

    fn clear(&self) {
        *locked(&self.up) = false;
    }

    /// True as soon as it is up, False when the time ran out first.
    fn wait(&self, time: Duration) -> bool {
        let end = Instant::now() + time;
        let mut up = locked(&self.up);
        while !*up {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            up = self.changed.wait_timeout(up, left).unwrap_or_else(|poisoned| poisoned.into_inner()).0;
        }
        true
    }
}

struct Stream {
    node: i64,
    x: i64,
    y: i64,
    width: i64,
    height: i64,
    scale: f64,
}

struct State {
    bus: Option<Bus>,
    session: Option<String>,
    /// Each monitor's stream: its node, its place and size in logical
    /// pixels, and the monitor's scale.
    streams: Vec<Stream>,
    /// The session while build_session makes it.
    pending_session: Option<String>,
    /// The session may use the clipboard (Start's answer).
    clipboard: bool,
    /// The devices the portal really granted, as bits.
    devices: i64,
    /// Why input was refused; set once, never tried again.
    denied: Option<String>,
    /// Sessions built since the last Notify* that went through.
    rebuilds: u32,
    /// A stored token was presented and no new one has come yet.
    token_spent: bool,
}

/// What the object shares with its clipboard thread.
struct Shared {
    state: Mutex<State>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        locked(&self.state)
    }

    /// The session bus, asked for once and kept.
    fn bus(&self, g: &Calls) -> Result<Bus, Failure> {
        if let Some(bus) = self.state().bus {
            return Ok(bus);
        }
        let bus = unsafe { Bus::session(g)? };
        let mut state = self.state();
        if let Some(first) = state.bus {
            unsafe { (g.g_object_unref)(bus.0) };
            return Ok(first);
        }
        state.bus = Some(bus);
        Ok(bus)
    }

    /// Answer one SelectionTransfer: write `data` into the file handle the
    /// portal hands over for `serial`, then say how it went.
    fn selection_write(&self, g: &Calls, serial: u32, data: &[u8]) -> bool {
        let Ok(bus) = self.bus(g) else { return false };
        let Some(session) = self.state().session.clone() else { return false };
        // No line once Python itself is ending: the thread outlives it.
        let warn = |line: String| {
            let _ = Python::try_attach(|py| drop(log(py, "warning", &line)));
        };
        let mut written = false;
        unsafe {
            let with = g.tuple(&[g.path(&session), (g.g_variant_new_uint32)(serial)]);
            let asked = bus.call_for_handles(g, PORTAL_BUS, PORTAL_PATH, IFACE_CLIPBOARD, "SelectionWrite", &with, c"(h)", CALL_TIMEOUT_MS);
            match &asked {
                Ok((reply, handles)) => match handles.get(g, reply) {
                    Ok(handle) => {
                        let wrote = write_all(handle, data);
                        libc::close(handle);
                        match wrote {
                            Ok(()) => written = true,
                            Err(why) => warn(format!("clipboard write failed: {why}")),
                        }
                    }
                    Err(Some(failure)) => warn(format!("clipboard write failed: {}", failure.words())),
                    Err(None) => warn("clipboard write failed: 'NoneType' object has no attribute 'get'".to_string()),
                },
                Err(failure) => warn(format!("clipboard write failed: {}", failure.words())),
            }
            let with = g.tuple(&[g.path(&session), (g.g_variant_new_uint32)(serial), (g.g_variant_new_boolean)(written as c_int)]);
            if let Err(failure) = bus.call(g, PORTAL_BUS, PORTAL_PATH, IFACE_CLIPBOARD, "SelectionWriteDone", Some(&with), None, CALL_TIMEOUT_MS) {
                warn(format!("SelectionWriteDone failed: {}", failure.message));
            }
            // The handles that came with the answer hold the pipe open too.
            // They are let go only now, as the Python file let them go: the
            // reader gets the text's end after the desktop heard how it
            // went, not before.
            drop(asked);
        }
        written
    }
}

/// All of `data` into a file handle. The error is in Python's words.
unsafe fn write_all(handle: c_int, mut data: &[u8]) -> Result<(), String> {
    while !data.is_empty() {
        let wrote = libc::write(handle, data.as_ptr().cast(), data.len());
        if wrote < 0 {
            let error = std::io::Error::last_os_error();
            if error.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            let number = error.raw_os_error().unwrap_or(0);
            let said = error.to_string();
            return Err(format!("[Errno {number}] {}", said.strip_suffix(&format!(" (os error {number})")).unwrap_or(&said)));
        }
        data = &data[wrote as usize..];
    }
    Ok(())
}

/// Serves the text paste_text put on the clipboard. The compositor asks for
/// it every time something pastes (the agent's ctrl+v now, the person's own
/// later) with a SelectionTransfer signal, and that must be answered at once
/// from a thread that runs a main context: the controller's thread is busy
/// sending keys at that moment. One thread for each PortalInput, and it
/// lives as long as the process.
struct ClipboardServer {
    owner: Arc<Shared>,
    data: Mutex<Vec<u8>>,
    /// The compositor said that the clipboard has our text.
    owned: Flag,
    served: Flag,
    ready: Flag,
}

impl ClipboardServer {
    fn start(owner: Arc<Shared>) -> Arc<ClipboardServer> {
        let server = Arc::new(ClipboardServer { owner, data: Mutex::new(Vec::new()), owned: Flag::default(), served: Flag::default(), ready: Flag::default() });
        let its = server.clone();
        let _ = thread::Builder::new().name("AutoCua-clipboard".to_string()).spawn(move || its.run());
        server
    }

    fn offer(&self, data: Vec<u8>) {
        *locked(&self.data) = data;
        self.owned.clear();
        self.served.clear();
        self.ready.wait(Duration::from_secs(2));
    }

    fn run(self: Arc<Self>) {
        let Some(g) = loaded() else { return };
        unsafe {
            let context = (g.g_main_context_new)();
            (g.g_main_context_push_thread_default)(context);
            let main_loop = (g.g_main_loop_new)(context, 0);
            let Ok(bus) = self.owner.bus(g) else { return };
            bus.listen(g, IFACE_CLIPBOARD, "SelectionTransfer", PORTAL_PATH, on_transfer, Arc::into_raw(self.clone()) as Ptr, None);
            bus.listen(g, IFACE_CLIPBOARD, "SelectionOwnerChanged", PORTAL_PATH, on_owner, Arc::into_raw(self.clone()) as Ptr, None);
            self.ready.set();
            (g.g_main_loop_run)(main_loop);
        }
    }
}

/// The SelectionTransfer signal: (session, mime type, serial).
unsafe extern "C" fn on_transfer(_bus: Ptr, _sender: Text, _path: Text, _interface: Text, _signal: Text, said: Ptr,
                                 data: Ptr) {
    let Some(g) = loaded() else { return };
    let server = &*(data as *const ClipboardServer);
    let said = Value((g.g_variant_ref)(said));
    if said.count() != 3 {
        return;
    }
    let (Some(session), Some(serial)) = (said.part(0).and_then(|session| session.text()), said.part(2).and_then(|serial| serial.whole())) else {
        return;
    };
    if server.owner.state().session.as_deref() != Some(session.as_str()) {
        return;
    }
    let data = locked(&server.data).clone();
    if server.owner.selection_write(g, serial as u32, &data) {
        server.served.set();
    }
}

/// The SelectionOwnerChanged signal: (session, options), session_is_owner
/// among them.
unsafe extern "C" fn on_owner(_bus: Ptr, _sender: Text, _path: Text, _interface: Text, _signal: Text, said: Ptr,
                              data: Ptr) {
    let Some(g) = loaded() else { return };
    let server = &*(data as *const ClipboardServer);
    let said = Value((g.g_variant_ref)(said));
    if said.count() != 2 {
        return;
    }
    let (session, options) = (said.part(0).and_then(|session| session.text()), said.part(1));
    if session.is_some() && server.owner.state().session == session
        && options.and_then(|options| options.find("session_is_owner")).is_some_and(|ours| ours.is_true())
    {
        server.owned.set();
    }
}

// ---------------------------------------------------------------- the key names

/// GDK's number for a key name. Its "unknown" (VoidSymbol, not 0) is None,
/// so an unknown key is an error and not a key press.
fn keyval(g: &Calls, name: &str) -> Option<c_uint> {
    let value = unsafe { (g.gdk_keyval_from_name)(c(name).as_ptr()) };
    (value != 0 && value != VOID_SYMBOL).then_some(value)
}

/// The X keysym name of a key that is no sign: NAMED_KEYSYMS, then f1 to f24.
fn named_keysym(key: &str) -> Option<String> {
    if let Some((_, name)) = NAMED_KEYSYMS.iter().find(|(written, _)| *written == key) {
        return Some(name.to_string());
    }
    let number = key.strip_prefix('f')?;
    let function: u32 = number.parse().ok()?;
    ((1..=24).contains(&function) && number == function.to_string()).then(|| format!("F{function}"))
}

/// The keysym of a key by the name the agent writes ("enter", "f5", "a",
/// "ctrl"), or None. One sign goes through Unicode.
#[pyfunction]
fn keysym_for(name: &Bound<'_, PyAny>) -> PyResult<Option<c_uint>> {
    if !name.is_truthy()? {
        return Ok(None);
    }
    let stripped = name.call_method0("strip")?;
    let key = stripped.call_method0("lower")?;
    if !key.is_truthy()? {
        return Ok(None);
    }
    let g = calls()?;
    if let Ok(key) = key.extract::<String>() {
        if let Some((_, name)) = MODIFIER_KEYSYMS.iter().find(|(written, _)| *written == key) {
            return Ok(keyval(g, name));
        }
        if let Some(name) = named_keysym(&key) {
            return Ok(keyval(g, &name));
        }
    }
    if stripped.len()? == 1 {
        let sign = code_points(&stripped)?.first().copied().unwrap_or(0);
        let value = unsafe { (g.gdk_unicode_to_keyval)(sign) };
        return Ok((value != 0).then_some(value));
    }
    Ok(keyval(g, &stripped.extract::<String>()?))
}

// ---------------------------------------------------------------- the session

/// One RemoteDesktop session: pointer and keyboard for the whole screen.
#[pyclass(frozen, module = "AutoCua.agent_native.linux.controller.tool.mouse_keyboard")]
pub struct PortalInput {
    shared: Arc<Shared>,
    /// Held while a session is built or closed (Python's self._lock).
    lock: Reentrant,
    /// The file the restore token is kept in (a pathlib.Path).
    token_file: Py<PyAny>,
    /// The buttons and keys that are down now, as Python sets: what
    /// release_all lets go of, in the order Python would.
    held_buttons: Py<PySet>,
    held_keys: Py<PySet>,
    /// The clipboard's thread, once a paste happened.
    clip_server: Mutex<Option<Arc<ClipboardServer>>>,
}

/// AutoCua_data/linux/remote_desktop.token: beside the rest of the person's
/// data, outside the install folder.
fn default_token_file(py: Python<'_>) -> PyResult<Bound<'_, PyAny>> {
    let data = py.import("AutoCua").and_then(|package| package.getattr("data_root")).and_then(|root| root.call0());
    let folder = match data.and_then(|root| root.div("linux")) {
        Ok(folder) => folder,
        Err(error) if ordinary(py, &error) => {
            py.import("pathlib")?.getattr("Path")?.call_method0("home")?.div(".local")?.div("share")?.div("AutoCua")?
        }
        Err(error) => return Err(error),
    };
    let how = PyDict::new(py);
    how.set_item("parents", true)?;
    how.set_item("exist_ok", true)?;
    folder.call_method("mkdir", (), Some(&how))?;
    folder.div("remote_desktop.token")
}

fn utf8(py: Python<'_>) -> PyResult<Bound<'_, PyDict>> {
    let how = PyDict::new(py);
    how.set_item("encoding", "utf-8")?;
    Ok(how)
}

impl PortalInput {
    fn make(py: Python<'_>, token_file: Option<&Bound<'_, PyAny>>) -> PyResult<PortalInput> {
        let token_file = match token_file {
            Some(given) if given.is_truthy()? => py.import("pathlib")?.getattr("Path")?.call1((given,))?,
            _ => default_token_file(py)?,
        };
        Ok(PortalInput {
            shared: Arc::new(Shared {
                state: Mutex::new(State {
                    bus: None,
                    session: None,
                    streams: Vec::new(),
                    pending_session: None,
                    clipboard: false,
                    devices: 0,
                    denied: None,
                    rebuilds: 0,
                    token_spent: false,
                }),
            }),
            lock: Reentrant::new(),
            token_file: token_file.unbind(),
            held_buttons: PySet::empty(py)?.unbind(),
            held_keys: PySet::empty(py)?.unbind(),
            clip_server: Mutex::new(None),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.shared.state()
    }

    // -------------------------------------------------- the portal's plumbing

    fn connection(&self, py: Python<'_>) -> PyResult<Bus> {
        let g = calls()?;
        if let Some(bus) = self.state().bus {
            return Ok(bus);
        }
        let shared = &self.shared;
        py.detach(|| shared.bus(g)).map_err(|failure| refused(format!("no session bus, so no desktop portal: {}", failure.message)))
    }

    /// The session's handle, for a call's arguments.
    fn session(&self, g: &Calls) -> PyResult<String> {
        match self.state().session.clone() {
            Some(session) if g.is_path(&session) => Ok(session),
            _ => Err(PyTypeError::new_err("the remote-desktop session has no handle (it ended meanwhile)")),
        }
    }

    /// Call a portal method that answers through a Request, and wait for its
    /// Response. Gives the results; raises PortalInputError when the person
    /// cancelled or the portal failed. `with` makes the arguments from the
    /// request's token.
    fn request(&self, py: Python<'_>, interface: &str, method: &str, with: impl Fn(&Calls, &str) -> Value) -> PyResult<Option<Value>> {
        let g = calls()?;
        let bus = self.connection(py)?;
        let token = format!("AutoCua{}", token_hex(py)?);
        let sender = unsafe { bus.name(g) }.get(1..).unwrap_or("").replace('.', "_");
        let request_path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
        let with = with(g, &token);
        let ended = py.detach(|| unsafe { ask(g, bus, interface, method, &with, &request_path, CONSENT_TIMEOUT) });
        match ended {
            Ended::Unavailable(why) => Err(refused(format!("{method}: the desktop portal is unavailable ({why})"))),
            Ended::Interrupted(error) => Err(error),
            Ended::Silent => Err(refused(format!(
                "{method}: no answer from the desktop portal within {CONSENT_TIMEOUT}s — the consent dialog may still be \
                 open; accept it and retry."))),
            Ended::Answered(0, results) => Ok(results),
            Ended::Answered(1, _) => Err(refused(format!(
                "{method}: the remote-desktop consent dialog was cancelled. AutoCua cannot click or type until you allow it \
                 to control the screen (Settings > Apps > Remote Desktop permissions)."))),
            Ended::Answered(code, _) => {
                // GNOME holds back every remote session while the screen is
                // locked (the shell's unlock mode forbids screencasts, and
                // mutter answers "Session creation inhibited"): the one
                // refusal the person can mend in a second, so it is named.
                if self.screen_locked(py) {
                    return Err(refused(format!(
                        "{method}: the screen is locked (screensaver active), and the desktop refuses remote control \
                         while it is. Unlock the screen and retry.")));
                }
                Err(refused(format!("{method}: the desktop portal refused (response code {code}).")))
            }
        }
    }

    /// True when the desktop's screensaver or lock screen is up. Asked only
    /// to explain a refused session, never to decide anything.
    fn screen_locked(&self, py: Python<'_>) -> bool {
        let Some(g) = loaded() else { return false };
        py.detach(|| unsafe {
            let Ok(bus) = Bus::session(g) else { return false };
            let active = bus.call(g, "org.gnome.ScreenSaver", "/org/gnome/ScreenSaver", "org.gnome.ScreenSaver", "GetActive", None, None, 2000);
            (g.g_object_unref)(bus.0);
            active.ok().and_then(|active| active.part(0)).is_some_and(|active| active.is_true())
        })
    }

    /// A plain RemoteDesktop method with no Request: the Notify* family.
    fn call(&self, py: Python<'_>, method: &str, with: Value) -> PyResult<()> {
        let g = calls()?;
        let bus = self.connection(py)?;
        let called = py.detach(|| unsafe { bus.call(g, PORTAL_BUS, PORTAL_PATH, IFACE_REMOTE_DESKTOP, method, Some(&with), None, CALL_TIMEOUT_MS) });
        let failure = match called {
            Ok(_) => {
                // The session works: the count of builds starts again.
                self.state().rebuilds = 0;
                return Ok(());
            }
            Err(failure) => failure,
        };
        let said = &failure.message;
        // A session that reaches us WITHOUT input devices refuses every
        // Notify* with "Session is not allowed to call Notify...". The check
        // at Start cannot catch this one: a token saved by an older build
        // restores such a session silently, with no box at all, so this is
        // the only place it ever shows. It is the same lasting refusal, and
        // the token that caused it is thrown away.
        if said.contains("not allowed to call Notify") {
            self.clear_token(py)?;
            self.state().denied = Some(DENIED_MESSAGE.to_string());
            log(py, "error", DENIED_MESSAGE)?;
            self.drop_session(py);
            return Err(refused(DENIED_MESSAGE));
        }
        // Only a session that is really GONE may be forgotten (the person
        // took it back, or the portal started again). Anything else is a
        // refused call on a LIVE session, and resetting it there is what
        // made a new consent box at every single click.
        if SESSION_GONE_ERRORS.iter().any(|name| *name == failure.remote || said.contains(name)) {
            self.drop_session(py);
        }
        Err(refused(format!("{method} failed: {said}")))
    }

    /// Forget the session AND tell the portal to close it. Only forgetting
    /// it left one RemoteDesktop and ScreenCast session in the compositor
    /// for each failure: the "Stop Screen Sharing" mark that outlived the run.
    fn drop_session(&self, py: Python<'_>) {
        let old = {
            let _held = self.lock.enter(py);
            let mut state = self.state();
            state.streams.clear();
            state.clipboard = false;
            state.session.take()
        };
        self.close_session(py, old.as_deref());
    }

    // -------------------------------------------------- the session

    /// The stored restore token, or None. What is no UUID is thrown away
    /// here and not handed to the portal: SelectDevices answers a bad token
    /// with InvalidArgument ("Restore token is not a valid UUID string") and
    /// ends the whole build, which no trying again mends until the file is
    /// gone.
    fn load_token(&self, py: Python<'_>) -> PyResult<Option<String>> {
        let read = self.token_file.bind(py).call_method("read_text", (), Some(&utf8(py)?)).and_then(|text| text.call_method0("strip"));
        let text = match read {
            Ok(text) => text,
            Err(error) if ordinary(py, &error) => return Ok(None),
            Err(error) => return Err(error),
        };
        if !text.is_truthy()? {
            return Ok(None);
        }
        match py.import("uuid")?.getattr("UUID")?.call1((&text,)) {
            Ok(_) => Ok(Some(text.extract()?)),
            Err(error) if error.is_instance_of::<PyValueError>(py) => {
                log(py, "warning", "the stored remote-desktop token is not a UUID; discarding it and asking for consent again")?;
                self.clear_token(py)?;
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    /// Keep a token. NO token is left alone, never a delete: GNOME leaves
    /// restore_token out whenever the person leaves "Remember This
    /// Selection" unticked, and taking that as "erase what you have" meant
    /// one Share without it destroyed a good stored grant. clear_token is
    /// the way to throw one away.
    fn save_token(&self, py: Python<'_>, token: Option<String>) -> PyResult<()> {
        let Some(token) = token.filter(|token| !token.is_empty()) else {
            return log(
                py,
                "info",
                "the portal returned no restore token (was 'Remember This Selection' unchecked?); the consent dialog will \
                 appear again next run",
            );
        };
        let file = self.token_file.bind(py);
        match file.call_method("write_text", (token,), Some(&utf8(py)?)) {
            Ok(_) => log(py, "info", &format!("remote-desktop grant stored in {}", file.str()?.to_string_lossy())),
            Err(error) if ordinary(py, &error) => {
                log(py, "warning", &format!("could not store the remote-desktop token: {}", words(py, &error)?))
            }
            Err(error) => Err(error),
        }
    }

    /// Throw away a token we know the portal will not honour.
    fn clear_token(&self, py: Python<'_>) -> PyResult<()> {
        self.state().token_spent = false;
        let file = self.token_file.bind(py);
        let gone = (|| {
            if file.call_method0("exists")?.is_truthy()? {
                file.call_method0("unlink")?;
                log(py, "info", "discarded the stored remote-desktop grant")?;
            }
            Ok(())
        })();
        match gone {
            Err(error) if ordinary(py, &error) => {
                log(py, "warning", &format!("could not remove the remote-desktop token: {}", words(py, &error)?))
            }
            other => other,
        }
    }

    /// Make and start the portal session once: a later call finds it there.
    /// A session whose making fails half way is closed again, so a refused
    /// consent, or one that ran out of time, leaves no half-built session.
    fn ensure(&self, py: Python<'_>) -> PyResult<()> {
        let _held = self.lock.enter(py);
        {
            let mut state = self.state();
            if state.session.is_some() {
                return Ok(());
            }
            // A refusal is final for the life of the process. Opening the
            // box again cannot mend a switch the person already answered,
            // and asking once an action is how this looked like a bug that
            // could not be fixed.
            if let Some(why) = &state.denied {
                return Err(refused(why.clone()));
            }
            if state.rebuilds >= MAX_REBUILDS {
                return Err(refused(format!(
                    "the remote-desktop session was rebuilt {} times without a single pointer or key event getting \
                     through. Not asking for consent again. Check that the desktop portal is running (xdg-desktop-portal \
                     plus the backend for your desktop, e.g. xdg-desktop-portal-gnome) and restart AutoCua.",
                    state.rebuilds)));
            }
            state.rebuilds += 1;
        }
        let built = match self.build_session(py) {
            Err(error) if error.is_instance_of::<PortalInputError>(py) => {
                let pending = self.state().pending_session.clone();
                self.close_session(py, pending.as_deref());
                self.burn_spent_token(py).and(Err(error))
            }
            other => other,
        };
        self.state().pending_session = None;
        built
    }

    /// Throw away a token that was presented and never replaced. The portal
    /// DELETES its half of the grant the moment SelectDevices takes the
    /// token ("Immediately delete them now as a safety measure") and only
    /// writes a new one inside Start. So a build that is cancelled or runs
    /// out of time leaves our file with a UUID the portal has erased: every
    /// later run presents it, gets NO error, and is asked all the same.
    /// With this, one clean consent.
    fn burn_spent_token(&self, py: Python<'_>) -> PyResult<()> {
        if self.state().token_spent {
            self.clear_token(py)?;
        }
        Ok(())
    }

    fn close_session(&self, py: Python<'_>, session: Option<&str>) {
        let (Some(session), Some(g)) = (session.filter(|session| !session.is_empty()), loaded()) else { return };
        if !g.is_path(session) {
            return;
        }
        if let Ok(bus) = self.connection(py) {
            let _ = py.detach(|| unsafe { bus.call(g, PORTAL_BUS, session, IFACE_SESSION, "Close", None, None, CALL_TIMEOUT_MS) });
        }
    }

    /// CreateSession, SelectDevices, SelectSources, Start, in that order;
    /// `ensure` puts the tidying up around it.
    fn build_session(&self, py: Python<'_>) -> PyResult<()> {
        let g = calls()?;
        let session_token = format!("AutoCua_s{}", token_hex(py)?);
        let results = self.request(py, IFACE_REMOTE_DESKTOP, "CreateSession", |g, token| unsafe {
            g.tuple(&[g.dict(&[("handle_token", g.string(token)), ("session_handle_token", g.string(&session_token))])])
        })?;
        let session = results.and_then(|results| results.find("session_handle")).and_then(|handle| handle.text());
        let Some(session) = session.filter(|session| !session.is_empty()) else {
            return Err(refused("CreateSession returned no session handle."));
        };
        if !g.is_path(&session) {
            return Err(PyTypeError::new_err(format!("the portal's session handle is no object path: {session}")));
        }
        self.state().pending_session = Some(session.clone());

        let restore = self.load_token(py)?;
        // From here the token is SPENT: the portal deletes its half as soon
        // as SelectDevices takes it, and only Start gives a new one.
        self.state().token_spent = restore.is_some();
        let devices = |g: &Calls, token: &str, restore: Option<&str>| unsafe {
            let mut options = vec![
                ("types", (g.g_variant_new_uint32)(DEVICE_KEYBOARD | DEVICE_POINTER)),
                ("persist_mode", (g.g_variant_new_uint32)(PERSIST_UNTIL_REVOKED)),
            ];
            if let Some(restore) = restore {
                options.push(("restore_token", g.string(restore)));
            }
            options.push(("handle_token", g.string(token)));
            g.tuple(&[g.path(&session), g.dict(&options)])
        };
        if let Err(error) = self.request(py, IFACE_REMOTE_DESKTOP, "SelectDevices", |g, token| devices(g, token, restore.as_deref())) {
            // A token the portal will not take ends the build at once. It is
            // thrown away and the person asked once, cleanly, and not failed
            // every run until somebody deletes the file by hand.
            if !error.is_instance_of::<PortalInputError>(py) {
                return Err(error);
            }
            let said = words(py, &error)?;
            if restore.is_none() || !said.to_lowercase().contains("token") {
                return Err(error);
            }
            log(py, "warning", &format!("the stored grant was rejected ({said}); asking for consent again"))?;
            self.clear_token(py)?;
            self.request(py, IFACE_REMOTE_DESKTOP, "SelectDevices", |g, token| devices(g, token, None))?;
        }

        // The monitors as screencast sources, for placing the pointer. Every
        // monitor, so the coordinates of all of them are found; nobody reads
        // the stream but the recorder.
        //
        // NO persist_mode or restore_token here. xdg-desktop-portal's
        // screencast refuses both for a session that is also a RemoteDesktop
        // one ("Remote desktop sessions cannot persist"), and the catch
        // below would turn that into a session without streams whose move()
        // silently falls back to the corner: the aim gone, no error raised.
        // The choice of monitors already rides in the RemoteDesktop restore
        // data.
        let sources = self.request(py, IFACE_SCREENCAST, "SelectSources", |g, token| unsafe {
            g.tuple(&[
                g.path(&session),
                g.dict(&[
                    ("handle_token", g.string(token)),
                    ("types", (g.g_variant_new_uint32)(SOURCE_MONITOR)),
                    ("multiple", (g.g_variant_new_boolean)(1)),
                    ("cursor_mode", (g.g_variant_new_uint32)(CURSOR_EMBEDDED)),
                ]),
            ])
        });
        if let Err(error) = sources {
            if !error.is_instance_of::<PortalInputError>(py) {
                return Err(error);
            }
            log(
                py,
                "warning",
                &format!("screencast sources unavailable ({}); pointer motion will use the corner-pin fallback", words(py, &error)?),
            )?;
        }

        // The clipboard rides on the same session and must be asked for
        // BEFORE Start: it is how text of several lines goes in. Our text is
        // offered as the selection and served to whatever the app in front
        // asks for after a ctrl+v (see paste_text).
        let bus = self.connection(py)?;
        let asked = py.detach(|| unsafe {
            let with = g.tuple(&[g.path(&session), g.dict(&[])]);
            bus.call(g, PORTAL_BUS, PORTAL_PATH, IFACE_CLIPBOARD, "RequestClipboard", Some(&with), None, CALL_TIMEOUT_MS)
        });
        if let Err(failure) = asked {
            log(
                py,
                "warning",
                &format!("clipboard portal unavailable ({}); multi-line text will be typed key by key", failure.message),
            )?;
        }

        let results = self.request(py, IFACE_REMOTE_DESKTOP, "Start", |g, token| unsafe {
            g.tuple(&[g.path(&session), g.string(""), g.dict(&[("handle_token", g.string(token))])])
        })?;
        let result = |key: &str| results.as_ref().and_then(|results| results.find(key));
        // WHICH DEVICES the person really granted: the field all of this
        // turns on. GNOME 49 and later show the consent box with "Allow
        // Remote Interaction" OFF; a click on Share with it off still
        // answers code 0 (the SCREEN CAST was granted) and gives devices=0.
        // Measured on GNOME 50.1: switch off -> devices 0, switch on ->
        // devices 3 (KEYBOARD|POINTER). Without this check the session looks
        // healthy and every Notify* is refused.
        let granted = result("devices").and_then(|devices| devices.whole()).unwrap_or(0);
        let needed = DEVICES_NEEDED as i64;
        if granted & needed == 0 {
            // The restore token is NOT kept: it would silently restore this
            // same session without input on every later run, with no box
            // left to mend it in.
            self.clear_token(py)?;
            self.close_session(py, Some(&session));
            {
                let mut state = self.state();
                state.pending_session = None;
                state.denied = Some(DENIED_MESSAGE.to_string());
            }
            log(py, "error", DENIED_MESSAGE)?;
            return Err(refused(DENIED_MESSAGE));
        }
        if granted & needed != needed {
            let missing = if granted & DEVICE_KEYBOARD as i64 == 0 { "keyboard" } else { "pointer" };
            log(
                py,
                "warning",
                &format!("the portal granted only part of the input: no {missing}. Actions that need it will fail; the rest still work."),
            )?;
        }
        let clipboard = result("clipboard_enabled").is_some_and(|enabled| enabled.is_true());
        {
            let mut state = self.state();
            state.devices = granted;
            state.clipboard = clipboard;
        }
        let scales = py.detach(|| monitor_scales(g, bus));
        let mut streams = Vec::new();
        if let Some(given) = result("streams").filter(|streams| streams.is_true()) {
            for at in 0..given.count() {
                let Some(stream) = given.part(at) else { continue };
                let (node, properties) = (stream.part(0), stream.part(1));
                let pair = |key: &str| -> (i64, i64) {
                    let found = properties.as_ref().and_then(|properties| properties.find(key));
                    let side = |at: usize| found.as_ref().and_then(|found| found.part(at)).and_then(|side| side.whole()).unwrap_or(0);
                    (side(0), side(1))
                };
                let ((x, y), (width, height)) = (pair("position"), pair("size"));
                let scale = scales.iter().find(|(place, _)| *place == (x, y)).map_or(1.0, |(_, scale)| *scale);
                streams.push(Stream { node: node.and_then(|node| node.whole()).unwrap_or(0), x, y, width, height, scale });
            }
        }
        let count = streams.len();
        self.state().streams = streams;
        self.save_token(py, result("restore_token").and_then(|token| token.text()))?;
        {
            let mut state = self.state();
            // Start gave a new one (or there is none).
            state.token_spent = false;
            state.session = Some(session);
        }
        let names: Vec<&str> = [(DEVICE_KEYBOARD, "keyboard"), (DEVICE_POINTER, "pointer")]
            .iter()
            .filter(|(bit, _)| granted & *bit as i64 != 0)
            .map(|(_, name)| *name)
            .collect();
        log(
            py,
            "info",
            &format!(
                "RemoteDesktop portal session ready ({count} monitor stream(s), {}, clipboard {})",
                names.join("+"),
                if clipboard { "on" } else { "off" }
            ),
        )
    }

    // -------------------------------------------------- the pointer

    /// Put the pointer at the logical screen coordinates (x, y). A stream's
    /// own space is the monitor's FRAMEBUFFER when GNOME scales a monitor
    /// (mutter finds the point as layout.x + stream_x / scale), so the
    /// logical distance is multiplied by the monitor's scale: nothing at
    /// scale 1, a miss by half the screen at 2 without it.
    fn move_to(&self, py: Python<'_>, x: &Bound<'_, PyAny>, y: &Bound<'_, PyAny>) -> PyResult<()> {
        self.ensure(py)?;
        let g = calls()?;
        let (x, y): (f64, f64) = (x.extract()?, y.extract()?);
        let hit = self.state().streams.iter().find_map(|stream| {
            let (left, top) = (stream.x as f64, stream.y as f64);
            (left <= x && x < (stream.x + stream.width) as f64 && top <= y && y < (stream.y + stream.height) as f64)
                .then_some((stream.node, left, top, stream.scale))
        });
        if let Some((node, left, top, scale)) = hit {
            let session = self.session(g)?;
            let with = unsafe {
                g.tuple(&[
                    g.path(&session),
                    g.dict(&[]),
                    (g.g_variant_new_uint32)(node as u32),
                    (g.g_variant_new_double)((x - left) * scale),
                    (g.g_variant_new_double)((y - top) * scale),
                ])
            };
            return self.call(py, "NotifyPointerMotionAbsolute", with);
        }
        // No stream holds the point: the pointer is pinned to the top left
        // corner (the compositor stops a huge move there) and walked over.
        for (dx, dy) in [(-1.0e5, -1.0e5), (x, y)] {
            let session = self.session(g)?;
            let with = unsafe { g.tuple(&[g.path(&session), g.dict(&[]), (g.g_variant_new_double)(dx), (g.g_variant_new_double)(dy)]) };
            self.call(py, "NotifyPointerMotion", with)?;
        }
        Ok(())
    }

    fn press_button(&self, py: Python<'_>, button: &Bound<'_, PyAny>, pressed: bool) -> PyResult<()> {
        self.ensure(py)?;
        let g = calls()?;
        let (session, code) = (self.session(g)?, whole32(py, button)?);
        let with = unsafe {
            g.tuple(&[
                g.path(&session),
                g.dict(&[]),
                (g.g_variant_new_int32)(code),
                (g.g_variant_new_uint32)(if pressed { PRESSED } else { RELEASED }),
            ])
        };
        self.call(py, "NotifyPointerButton", with)?;
        let held = self.held_buttons.bind(py);
        if pressed {
            held.add(button)?;
        } else {
            held.discard(button)?;
        }
        Ok(())
    }

    // -------------------------------------------------- the keyboard

    fn press_key(&self, py: Python<'_>, keysym: &Bound<'_, PyAny>, pressed: bool) -> PyResult<()> {
        self.ensure(py)?;
        let g = calls()?;
        let (session, code) = (self.session(g)?, whole32(py, keysym)?);
        let with = unsafe {
            g.tuple(&[
                g.path(&session),
                g.dict(&[]),
                (g.g_variant_new_int32)(code),
                (g.g_variant_new_uint32)(if pressed { PRESSED } else { RELEASED }),
            ])
        };
        self.call(py, "NotifyKeyboardKeysym", with)?;
        let held = self.held_keys.bind(py);
        if pressed {
            held.add(keysym)?;
        } else {
            held.discard(keysym)?;
        }
        Ok(())
    }

    fn tap_key(&self, py: Python<'_>, keysym: &Bound<'_, PyAny>) -> PyResult<()> {
        self.press_key(py, keysym, true)?;
        rest(py, KEY_HOLD)?;
        self.press_key(py, keysym, false)
    }

    /// Hold `modifiers` (keysyms), tap `keysym`, let go in reverse.
    fn press_chord(&self, py: Python<'_>, modifiers: &Bound<'_, PyAny>, keysym: &Bound<'_, PyAny>) -> PyResult<()> {
        for modifier in modifiers.try_iter()? {
            self.press_key(py, &modifier?, true)?;
            rest(py, 0.02)?;
        }
        // The modifiers are let go whatever the tap did; a letting go that
        // fails is what the caller hears, as from Python's `finally`.
        let tapped = self.tap_key(py, keysym);
        for modifier in py.import("builtins")?.getattr("reversed")?.call1((modifiers,))?.try_iter()? {
            self.press_key(py, &modifier?, false)?;
            rest(py, 0.02)?;
        }
        tapped
    }

    // -------------------------------------------------- the clipboard, the end

    /// The clipboard's thread, started by the first paste.
    fn clipboard_server(&self) -> Arc<ClipboardServer> {
        let mut server = locked(&self.clip_server);
        server.get_or_insert_with(|| ClipboardServer::start(self.shared.clone())).clone()
    }

    /// Let go of everything this session still holds down: the emergency
    /// stop. It never raises.
    fn let_go(&self, py: Python<'_>) -> PyResult<()> {
        if self.state().session.is_none() {
            return Ok(());
        }
        let list = py.import("builtins")?.getattr("list")?;
        for button in list.call1((self.held_buttons.bind(py),))?.try_iter()? {
            match self.press_button(py, &button?, false) {
                Err(error) if !ordinary(py, &error) => return Err(error),
                _ => {}
            }
        }
        for key in list.call1((self.held_keys.bind(py),))?.try_iter()? {
            match self.press_key(py, &key?, false) {
                Err(error) if !ordinary(py, &error) => return Err(error),
                _ => {}
            }
        }
        Ok(())
    }
}

/// Eight signs of chance for a request's name, as Python's secrets gives them.
fn token_hex(py: Python<'_>) -> PyResult<String> {
    py.import("secrets")?.call_method1("token_hex", (4,))?.extract()
}

/// The scale of every logical monitor by its place, from mutter's
/// DisplayConfig: the same layout the screencast streams are placed in.
/// Empty (so every stream gets scale 1.0) when the compositor is not mutter.
fn monitor_scales(g: &Calls, bus: Bus) -> Vec<((i64, i64), f64)> {
    let state = unsafe {
        bus.call(g, "org.gnome.Mutter.DisplayConfig", "/org/gnome/Mutter/DisplayConfig", "org.gnome.Mutter.DisplayConfig",
                 "GetCurrentState", None, None, 3000)
    };
    let mut scales: Vec<((i64, i64), f64)> = Vec::new();
    let Ok(state) = state else { return scales };
    if state.count() != 4 {
        return scales;
    }
    let Some(logical) = state.part(2) else { return scales };
    for at in 0..logical.count() {
        let Some(monitor) = logical.part(at) else { continue };
        let side = |at: usize| monitor.part(at).and_then(|side| side.number());
        let (Some(x), Some(y), Some(scale)) = (side(0), side(1), side(2)) else { continue };
        let (place, scale) = ((x.trunc() as i64, y.trunc() as i64), if scale > 0.0 { scale } else { 1.0 });
        // A place said twice keeps the later scale, as a Python dict does.
        match scales.iter_mut().find(|(known, _)| *known == place) {
            Some(known) => known.1 = scale,
            None => scales.push((place, scale)),
        }
    }
    scales
}

#[pymethods]
impl PortalInput {
    #[new]
    #[pyo3(signature = (token_file = None))]
    fn new(py: Python<'_>, token_file: Option<&Bound<'_, PyAny>>) -> PyResult<PortalInput> {
        PortalInput::make(py, token_file)
    }

    #[getter(_session)]
    fn its_session(&self) -> Option<String> {
        self.state().session.clone()
    }

    #[getter(_pending_session)]
    fn its_pending_session(&self) -> Option<String> {
        self.state().pending_session.clone()
    }

    #[getter(_streams)]
    fn its_streams(&self) -> Vec<(i64, i64, i64, i64, i64, f64)> {
        self.state().streams.iter().map(|stream| (stream.node, stream.x, stream.y, stream.width, stream.height, stream.scale)).collect()
    }

    #[getter(_clipboard)]
    fn its_clipboard(&self) -> bool {
        self.state().clipboard
    }

    #[getter(_devices)]
    fn its_devices(&self) -> i64 {
        self.state().devices
    }

    #[getter(_denied)]
    fn its_denied(&self) -> Option<String> {
        self.state().denied.clone()
    }

    #[getter(_rebuilds)]
    fn its_rebuilds(&self) -> u32 {
        self.state().rebuilds
    }

    #[getter(_token_spent)]
    fn its_token_spent(&self) -> bool {
        self.state().token_spent
    }

    #[getter(_token_file)]
    fn its_token_file(&self, py: Python<'_>) -> Py<PyAny> {
        self.token_file.clone_ref(py)
    }

    #[getter(_held_buttons)]
    fn its_held_buttons(&self, py: Python<'_>) -> Py<PySet> {
        self.held_buttons.clone_ref(py)
    }

    #[getter(_held_keys)]
    fn its_held_keys(&self, py: Python<'_>) -> Py<PySet> {
        self.held_keys.clone_ref(py)
    }

    /// Make and start the portal session once (a later call finds it there).
    fn ensure_session(&self, py: Python<'_>) -> PyResult<()> {
        self.ensure(py)
    }

    fn close(&self, py: Python<'_>) -> PyResult<()> {
        let _held = self.lock.enter(py);
        if self.state().session.is_none() {
            return Ok(());
        }
        match self.let_go(py) {
            Err(error) if !ordinary(py, &error) => return Err(error),
            _ => {}
        }
        let session = self.state().session.clone();
        self.close_session(py, session.as_deref());
        let mut state = self.state();
        state.session = None;
        state.streams.clear();
        Ok(())
    }

    /// Put the pointer at the logical screen coordinates (x, y).
    #[pyo3(name = "move")]
    fn move_(&self, py: Python<'_>, x: &Bound<'_, PyAny>, y: &Bound<'_, PyAny>) -> PyResult<()> {
        self.move_to(py, x, y)
    }

    fn button(&self, py: Python<'_>, button: &Bound<'_, PyAny>, pressed: &Bound<'_, PyAny>) -> PyResult<()> {
        self.press_button(py, button, pressed.is_truthy()?)
    }

    /// Move to (x, y) and click `count` times (2 a double, 3 a triple click).
    #[pyo3(signature = (x, y, button = Given::Missing, count = Given::Missing))]
    fn click<'py>(&self, py: Python<'py>, x: &Bound<'py, PyAny>, y: &Bound<'py, PyAny>, button: Given<'py>, count: Given<'py>) -> PyResult<()> {
        let button = button.or_number(py, BTN_LEFT)?;
        self.move_to(py, x, y)?;
        rest(py, 0.05)?;
        let count: i64 = count.or_number(py, 1)?.extract()?;
        for click in 0..count {
            self.press_button(py, &button, true)?;
            rest(py, BUTTON_HOLD)?;
            self.press_button(py, &button, false)?;
            if click + 1 < count {
                rest(py, CLICK_GAP)?;
            }
        }
        Ok(())
    }

    /// Wheel notches at (x, y): more than 0 scrolls down, or right.
    #[pyo3(signature = (x, y, steps, horizontal = Given::Missing))]
    fn scroll<'py>(&self, py: Python<'py>, x: &Bound<'py, PyAny>, y: &Bound<'py, PyAny>, steps: &Bound<'py, PyAny>, horizontal: Given<'py>)
                   -> PyResult<()> {
        self.move_to(py, x, y)?;
        rest(py, 0.05)?;
        let g = calls()?;
        let axis = if horizontal.truth(false)? { AXIS_HORIZONTAL } else { AXIS_VERTICAL };
        // Python's own arithmetic, so a number of any kind.
        let step: i32 = if steps.gt(0)? { 1 } else { -1 };
        let builtins = py.import("builtins")?;
        let notches: u64 = builtins.getattr("abs")?.call1((builtins.getattr("int")?.call1((steps,))?,))?.extract()?;
        for _ in 0..notches {
            let session = self.session(g)?;
            let with = unsafe { g.tuple(&[g.path(&session), g.dict(&[]), (g.g_variant_new_uint32)(axis), (g.g_variant_new_int32)(step)]) };
            self.call(py, "NotifyPointerAxisDiscrete", with)?;
            rest(py, 0.03)?;
        }
        Ok(())
    }

    #[pyo3(signature = (x1, y1, x2, y2, steps = Given::Missing, button = Given::Missing))]
    #[allow(clippy::too_many_arguments)]
    fn drag<'py>(&self, py: Python<'py>, x1: &Bound<'py, PyAny>, y1: &Bound<'py, PyAny>, x2: &Bound<'py, PyAny>, y2: &Bound<'py, PyAny>,
                 steps: Given<'py>, button: Given<'py>) -> PyResult<()> {
        let button = button.or_number(py, BTN_LEFT)?;
        self.move_to(py, x1, y1)?;
        rest(py, 0.05)?;
        self.press_button(py, &button, true)?;
        rest(py, 0.05)?;
        let steps: i64 = steps.or_number(py, 20)?.extract()?;
        let whole = py.import("builtins")?.getattr("int")?;
        for step in 1..=steps {
            // Python's own arithmetic, so a number of any kind: int(a + (b - a) * t).
            let part = step as f64 / steps as f64;
            let between = |from: &Bound<'py, PyAny>, to: &Bound<'py, PyAny>| whole.call1((from.add(to.sub(from)?.mul(part)?)?,));
            self.move_to(py, &between(x1, x2)?, &between(y1, y2)?)?;
            rest(py, 0.015)?;
        }
        self.press_button(py, &button, false)
    }

    fn key(&self, py: Python<'_>, keysym: &Bound<'_, PyAny>, pressed: &Bound<'_, PyAny>) -> PyResult<()> {
        self.press_key(py, keysym, pressed.is_truthy()?)
    }

    fn tap(&self, py: Python<'_>, keysym: &Bound<'_, PyAny>) -> PyResult<()> {
        self.tap_key(py, keysym)
    }

    /// Hold `modifiers` (keysyms), tap `keysym`, let go in reverse.
    fn chord(&self, py: Python<'_>, modifiers: &Bound<'_, PyAny>, keysym: &Bound<'_, PyAny>) -> PyResult<()> {
        self.press_chord(py, modifiers, keysym)
    }

    /// One key press for each sign: the way canvases, terminals and anything
    /// that watches key events need. A newline is Return, a tab is Tab;
    /// every other sign is sent as its Unicode keysym, which the compositor
    /// puts on the current layout (holding Shift or AltGr for the level) or
    /// on a spare key when the layout lacks it, so accented and non-Latin
    /// text types too. A key goes down and up at once, and `interval` seconds
    /// later the next one goes: it is the app that needs the time, and it takes
    /// them in their order. False when `stop` (a threading.Event) fired part way.
    #[pyo3(signature = (text, interval = TYPE_INTERVAL, stop = None))]
    fn type_text(&self, py: Python<'_>, text: &Bound<'_, PyAny>, interval: f64, stop: Option<&Bound<'_, PyAny>>) -> PyResult<bool> {
        self.ensure(py)?;
        let g = calls()?;
        for sign in code_points(text)? {
            if let Some(stop) = stop {
                if stop.call_method0("is_set")?.is_truthy()? {
                    return Ok(false);
                }
            }
            let keysym = match sign {
                0x0d => continue,
                0x0a => keyval(g, "Return"),
                0x09 => keyval(g, "Tab"),
                sign => Some(unsafe { (g.gdk_unicode_to_keyval)(sign) }).filter(|keysym| *keysym != 0),
            };
            let Some(keysym) = keysym else { continue };
            let keysym = keysym.into_pyobject(py)?;
            self.press_key(py, keysym.as_any(), true)?;
            self.press_key(py, keysym.as_any(), false)?;
            rest(py, interval)?;
        }
        Ok(true)
    }

    /// Put `text` in at the cursor as it is: offer it as the clipboard's
    /// selection through the portal, send ctrl+v, and serve the request of
    /// the app in front for the data. Text of several lines goes this way,
    /// so editors that indent by themselves do not pile up the indent a
    /// typed Return would set off (the Mac controller's clipboard rule).
    ///
    /// The text stays on the clipboard afterwards and is served by a thread
    /// for the life of the process, so the person's own later ctrl+v works:
    /// Wayland has no way to hand a selection back to who had it before.
    /// Raises PortalInputError when the session may not use the clipboard;
    /// the callers then type.
    ///
    /// No step of it rests for longer than it takes: ctrl+v goes once the
    /// compositor says it has the text, and once the app has collected the
    /// text, `landed` (a callable) is asked whether it is in: the text field
    /// itself tells the caller. Without one, or while it says no, the text
    /// has 0.3 s to land, 1 ms a sign when that is longer.
    #[pyo3(signature = (text, landed = None))]
    fn paste_text(&self, py: Python<'_>, text: &Bound<'_, PyAny>, landed: Option<&Bound<'_, PyAny>>) -> PyResult<()> {
        self.ensure(py)?;
        if !self.state().clipboard {
            return Err(refused("the portal session has no clipboard access"));
        }
        let g = calls()?;
        let server = self.clipboard_server();
        let data: Vec<u8> = text.call_method1("encode", ("utf-8",))?.extract()?;
        py.detach(|| server.offer(data));
        let (bus, session) = (self.connection(py)?, self.session(g)?);
        let set = py.detach(|| unsafe {
            let with = g.tuple(&[g.path(&session), g.dict(&[("mime_types", g.strings(&CLIPBOARD_MIMES))])]);
            bus.call(g, PORTAL_BUS, PORTAL_PATH, IFACE_CLIPBOARD, "SetSelection", Some(&with), None, CALL_TIMEOUT_MS)
        });
        if let Err(failure) = set {
            return Err(refused(format!("SetSelection failed: {}", failure.message)));
        }
        // The compositor takes the new selection first, and says so.
        py.detach(|| server.owned.wait(Duration::from_secs_f64(CLIPBOARD_TIMEOUT)));
        let control = keyval(g, "Control_L").into_pyobject(py)?;
        let v = unsafe { (g.gdk_unicode_to_keyval)('v' as u32) }.into_pyobject(py)?;
        self.press_key(py, control.as_any(), true)?;
        let pressed = self.press_key(py, v.as_any(), true).and_then(|()| self.press_key(py, v.as_any(), false));
        // Ctrl is let go whatever the v did.
        self.press_key(py, control.as_any(), false)?;
        pressed?;
        let end = Instant::now() + Duration::from_secs_f64(PASTE_TIMEOUT);
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if py.detach(|| server.served.wait(left.min(PIECE))) {
                break;
            }
            if left.is_zero() {
                return Err(refused("the focused app never collected the pasted text (nothing accepts a paste there?)"));
            }
            py.check_signals()?;
        }
        // The app has the text now, and puts it in.
        let signs = text.len()? as f64 * 0.001;
        let end = Instant::now() + Duration::from_secs_f64(if signs > 0.3 { signs } else { 0.3 });
        while Instant::now() < end {
            if let Some(landed) = landed {
                if landed.call0()?.is_truthy()? {
                    break;
                }
            }
            rest(py, 0.005)?;
        }
        Ok(())
    }

    /// (fd, node_id) to read the screencast of the monitor at (0, 0), for
    /// the run recorder (utils/run_recorder.py). It rides on this same
    /// session, so recording never opens a second consent box. The caller
    /// owns the fd. None when there is no session yet, or it has no stream.
    ///
    /// It never opens the consent box itself: while that box is up the agent
    /// goes on working and could click it. With a stored grant the session
    /// comes back silently, so it is built here; without one the recorder
    /// waits for the agent's first action to build it.
    fn pipewire_stream(&self, py: Python<'_>) -> PyResult<Option<(c_int, i64)>> {
        let _held = self.lock.enter(py);
        if self.state().session.is_none() {
            if !self.token_file.bind(py).call_method0("exists")?.is_truthy()? {
                return Ok(None);
            }
            self.ensure(py)?;
        }
        let g = calls()?;
        let node = {
            let state = self.state();
            let Some(first) = state.streams.first() else { return Ok(None) };
            state.streams.iter().find(|stream| (stream.x, stream.y) == (0, 0)).unwrap_or(first).node
        };
        let (bus, session) = (self.connection(py)?, self.session(g)?);
        let opened = py.detach(|| unsafe {
            let with = g.tuple(&[g.path(&session), g.dict(&[])]);
            let (reply, handles) = bus
                .call_for_handles(g, PORTAL_BUS, PORTAL_PATH, IFACE_SCREENCAST, "OpenPipeWireRemote", &with, c"(h)", CALL_TIMEOUT_MS)
                .map_err(Some)?;
            handles.get(g, &reply)
        });
        match opened {
            Ok(handle) => Ok(Some((handle, node))),
            Err(Some(failure)) => Err(failure.raise(py)),
            Err(None) => Err(PyAttributeError::new_err("'NoneType' object has no attribute 'get'")),
        }
    }

    /// Let go of everything this session still holds down: the emergency
    /// stop. It never raises.
    fn release_all(&self, py: Python<'_>) -> PyResult<()> {
        self.let_go(py)
    }
}

// ---------------------------------------------------------------- the one object of the process

static INPUT_LOCK: Reentrant = Reentrant::new();
static INPUT: Mutex<Option<Py<PortalInput>>> = Mutex::new(None);

fn shared_input(py: Python<'_>, create: &Given<'_>) -> PyResult<Option<Py<PortalInput>>> {
    // It is there in all calls but the first: no wait for the maker's lock.
    if let Some(input) = locked(&INPUT).as_ref() {
        return Ok(Some(input.clone_ref(py)));
    }
    let _held = INPUT_LOCK.enter(py);
    if let Some(input) = locked(&INPUT).as_ref() {
        return Ok(Some(input.clone_ref(py)));
    }
    if !create.truth(true)? {
        return Ok(None);
    }
    let made = Py::new(py, PortalInput::make(py, None)?)?;
    *locked(&INPUT) = Some(made.clone_ref(py));
    Ok(Some(made))
}

/// The PortalInput of the whole process (one portal session a process), or
/// None when `create` is False and none is there yet: so an emergency stop
/// never opens a consent box.
#[pyfunction]
#[pyo3(signature = (create = Given::Missing))]
fn get_input(py: Python<'_>, create: Given<'_>) -> PyResult<Option<Py<PortalInput>>> {
    shared_input(py, &create)
}

/// By hand, for a look at the session:
///   python -c "from AutoCua.linux.controller.tool.mouse_keyboard import _selftest; _selftest()"
/// It opens the portal session (the consent box of the first time appears
/// here), saves the restore token, and shows that the pointer moves: it is
/// put at the middle of the main monitor. Nothing is clicked or typed.
#[pyfunction(name = "_selftest")]
fn selftest(py: Python<'_>) -> PyResult<()> {
    let get_screen = py.import("AutoCua.linux.tree.element")?.getattr("get_screen")?;
    let Some(input) = shared_input(py, &Given::Missing)? else { return Ok(()) };
    let input = input.bind(py).get();
    let print = py.import("builtins")?.getattr("print")?;
    print.call1(("Opening the RemoteDesktop portal session — accept the consent dialog if one appears (only the first time)...",))?;
    if let Err(error) = input.ensure(py) {
        if !error.is_instance_of::<PortalInputError>(py) {
            return Err(error);
        }
        print.call1((format!("FAILED: {}", words(py, &error)?),))?;
        return Err(PySystemExit::new_err(1));
    }
    let (devices, mut streams) = (input.state().devices, Vec::new());
    for (node, x, y, width, height, scale) in input.its_streams() {
        let scale = PyFloat::new(py, scale).str()?.to_string_lossy().into_owned();
        streams.push(format!("node {node} at {x},{y} {width}x{height} scale {scale}"));
    }
    let streams = if streams.is_empty() { "none".to_string() } else { streams.join(", ") };
    let granted: Vec<&str> = [(DEVICE_KEYBOARD, "keyboard"), (DEVICE_POINTER, "pointer")]
        .iter()
        .filter(|(bit, _)| devices & *bit as i64 != 0)
        .map(|(_, name)| *name)
        .collect();
    let granted = if granted.is_empty() { "NONE".to_string() } else { granted.join("+") };
    print.call1((format!("Session ready. Devices granted: {granted}. Monitor streams: {streams}"),))?;
    print.call1((format!(
        "Restore token saved to {} — later sessions are silent.",
        input.token_file.bind(py).str()?.to_string_lossy()
    ),))?;
    let screen = get_screen.call0()?;
    let middle = |from: &str, size: &str| screen.get_item(from)?.add(screen.get_item(size)?.floor_div(2)?);
    let (x, y) = (middle("x", "width")?, middle("y", "height")?);
    input.move_to(py, &x, &y)?;
    print.call1((format!(
        "Pointer moved to the screen centre ({}, {}). If it did not move, clicks will not land either.",
        x.str()?.to_string_lossy(),
        y.str()?.to_string_lossy()
    ),))?;
    Ok(())
}

// ---------------------------------------------------------------- its part

/// Fills AutoCua.agent_native.linux.controller.tool.mouse_keyboard with what
/// input_portal.py had: its numbers and names, PortalInputError, keysym_for,
/// PortalInput, get_input and _selftest.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = m.py();
    for (name, text) in [
        ("PORTAL_BUS", PORTAL_BUS),
        ("PORTAL_PATH", PORTAL_PATH),
        ("IFACE_REMOTE_DESKTOP", IFACE_REMOTE_DESKTOP),
        ("IFACE_SCREENCAST", IFACE_SCREENCAST),
        ("IFACE_REQUEST", IFACE_REQUEST),
        ("IFACE_SESSION", IFACE_SESSION),
        ("IFACE_CLIPBOARD", IFACE_CLIPBOARD),
        ("DENIED_MESSAGE", DENIED_MESSAGE),
    ] {
        m.add(name, text)?;
    }
    for (name, number) in [
        ("DEVICE_KEYBOARD", DEVICE_KEYBOARD as i64),
        ("DEVICE_POINTER", DEVICE_POINTER as i64),
        ("DEVICES_NEEDED", DEVICES_NEEDED as i64),
        ("SOURCE_MONITOR", SOURCE_MONITOR as i64),
        ("CURSOR_EMBEDDED", CURSOR_EMBEDDED as i64),
        ("PERSIST_UNTIL_REVOKED", PERSIST_UNTIL_REVOKED as i64),
        ("BTN_LEFT", BTN_LEFT as i64),
        ("BTN_RIGHT", BTN_RIGHT as i64),
        ("BTN_MIDDLE", BTN_MIDDLE as i64),
        ("PRESSED", PRESSED as i64),
        ("RELEASED", RELEASED as i64),
        ("AXIS_VERTICAL", AXIS_VERTICAL as i64),
        ("AXIS_HORIZONTAL", AXIS_HORIZONTAL as i64),
        ("CONSENT_TIMEOUT", CONSENT_TIMEOUT as i64),
        ("MAX_REBUILDS", MAX_REBUILDS as i64),
        ("CALL_TIMEOUT_MS", CALL_TIMEOUT_MS as i64),
    ] {
        m.add(name, number)?;
    }
    for (name, seconds) in [
        ("BUTTON_HOLD", BUTTON_HOLD),
        ("CLICK_GAP", CLICK_GAP),
        ("KEY_HOLD", KEY_HOLD),
        ("TYPE_INTERVAL", TYPE_INTERVAL),
        ("PASTE_TIMEOUT", PASTE_TIMEOUT),
    ] {
        m.add(name, seconds)?;
    }
    m.add("SESSION_GONE_ERRORS", PyFrozenSet::new(py, SESSION_GONE_ERRORS)?)?;
    m.add("CLIPBOARD_MIMES", PyList::new(py, CLIPBOARD_MIMES)?)?;
    let modifiers = PyDict::new(py);
    for (written, name) in MODIFIER_KEYSYMS {
        modifiers.set_item(written, name)?;
    }
    m.add("MODIFIER_KEYSYMS", modifiers)?;
    let named = PyDict::new(py);
    for (written, name) in NAMED_KEYSYMS {
        named.set_item(written, name)?;
    }
    for function in 1..=24 {
        named.set_item(format!("f{function}"), format!("F{function}"))?;
    }
    m.add("NAMED_KEYSYMS", named)?;
    let error = py.get_type::<PortalInputError>();
    error.setattr("__module__", MODULE)?;
    m.add("PortalInputError", error)?;
    m.add_function(wrap_pyfunction!(keysym_for, m)?)?;
    m.add_function(wrap_pyfunction!(get_input, m)?)?;
    m.add_function(wrap_pyfunction!(selftest, m)?)?;
    m.add_class::<PortalInput>()
}
