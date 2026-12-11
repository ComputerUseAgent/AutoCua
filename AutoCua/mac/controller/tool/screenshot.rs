//! screenshot: the Mac's `screenshot` tool, the picture of one element saved
//! as a PNG file (mac/controller/view.py uses it).
//!
//! macOS gives one picture of everything on screen. The element's rectangle
//! is cut out of it: the rectangle is in points and the picture in pixels, so
//! each side is first multiplied by the main screen's scale (2 on a Retina
//! screen). A part of the rectangle that lies outside the picture stays empty
//! (transparent). The piece is saved as screenshot_<element>_<date>_<time>.png
//! in the shell tool's folder, or on the Desktop when there is no such folder,
//! and the reply names the file.
//!
//! macOS's own frameworks take the picture (CoreGraphics), tell the scale
//! (AppKit) and write the PNG (ImageIO). They are loaded when a screenshot is
//! taken, and their functions are found by name then: this extension is also
//! loaded by programs that never take a picture (the coder, the browser
//! agent), and those do not load them.

use std::ffi::{c_char, c_void};
use std::mem::transmute;
use std::ptr::{null, null_mut};

use pyo3::exceptions::{PyException, PyRuntimeError};
use pyo3::prelude::*;
use pyo3::types::PyDict;

/// The name the tool's log lines go under (what the Python file's was).
const LOGGER: &str = "AutoCua.mac.controller.tool.screenshot";

type Id = *mut c_void;
type Sel = *const c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct Point {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Size {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Rect {
    origin: Point,
    size: Size,
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(object: *const c_void);
    fn CFDataGetBytePtr(data: *const c_void) -> *const u8;
    fn CFDataGetLength(data: *const c_void) -> isize;
    fn CFURLCreateFromFileSystemRepresentation(allocator: *const c_void, path: *const u8, length: isize,
                                               is_folder: u8) -> *const c_void;
    fn CFStringCreateWithCString(allocator: *const c_void, text: *const c_char, encoding: u32) -> *const c_void;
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
/// dlsym's "look in everything that is loaded" (macOS's RTLD_DEFAULT).
const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
/// kCGWindowListOptionOnScreenOnly, kCGNullWindowID, kCGWindowImageDefault.
const ON_SCREEN_ONLY: u32 = 1;
const NO_WINDOW: u32 = 0;
const IMAGE_DEFAULT: u32 = 0;
/// kCGImageAlphaLast: red, green, blue, then alpha, the colours not
/// multiplied by it.
const ALPHA_LAST: u32 = 3;
const UTF8: u32 = 0x0800_0100;

/// A text for C, ended by a zero.
macro_rules! text {
    ($text:literal) => {
        concat!($text, "\0").as_ptr().cast::<c_char>()
    };
}

/// A function or a value of macOS by its name, as the kind it is.
macro_rules! named {
    ($name:literal) => {{
        let found = dlsym(RTLD_DEFAULT, text!($name));
        if found.is_null() {
            return Err(format!("this macOS has no {}", $name));
        }
        transmute(found)
    }};
}

/// macOS's picture functions, found by name once the frameworks are loaded.
struct Mac {
    capture: unsafe extern "C" fn(Rect, u32, u32, u32) -> Id,
    everything: Rect,
    width: unsafe extern "C" fn(Id) -> usize,
    height: unsafe extern "C" fn(Id) -> usize,
    row: unsafe extern "C" fn(Id) -> usize,
    pixel_bits: unsafe extern "C" fn(Id) -> usize,
    provider: unsafe extern "C" fn(Id) -> Id,
    bytes: unsafe extern "C" fn(Id) -> Id,
    provider_of: unsafe extern "C" fn(*mut c_void, *const c_void, usize, *const c_void) -> Id,
    colours: unsafe extern "C" fn() -> Id,
    image: unsafe extern "C" fn(usize, usize, usize, usize, usize, Id, u32, Id, *const f64, bool, i32) -> Id,
    file: unsafe extern "C" fn(Id, Id, usize, Id) -> Id,
    add: unsafe extern "C" fn(Id, Id, Id),
    finish: unsafe extern "C" fn(Id) -> bool,
}

impl Mac {
    unsafe fn load() -> Result<Mac, String> {
        for framework in [text!("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics"),
                          text!("/System/Library/Frameworks/ImageIO.framework/ImageIO"),
                          text!("/System/Library/Frameworks/AppKit.framework/AppKit")] {
            dlopen(framework, RTLD_LAZY);
        }
        let everything: *const Rect = named!("CGRectInfinite");
        Ok(Mac {
            capture: named!("CGWindowListCreateImage"),
            everything: *everything,
            width: named!("CGImageGetWidth"),
            height: named!("CGImageGetHeight"),
            row: named!("CGImageGetBytesPerRow"),
            pixel_bits: named!("CGImageGetBitsPerPixel"),
            provider: named!("CGImageGetDataProvider"),
            bytes: named!("CGDataProviderCopyData"),
            provider_of: named!("CGDataProviderCreateWithData"),
            colours: named!("CGColorSpaceCreateDeviceRGB"),
            image: named!("CGImageCreate"),
            file: named!("CGImageDestinationCreateWithURL"),
            add: named!("CGImageDestinationAddImage"),
            finish: named!("CGImageDestinationFinalize"),
        })
    }
}

/// Something macOS made for us: given back to it when it is not needed any
/// more. Empty when macOS made nothing.
struct Held(*const c_void);

impl Drop for Held {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) }
        }
    }
}

/// The picture of everything on screen: its size in pixels, the bytes of one
/// line, and the bytes themselves (4 a pixel: blue, green, red, alpha).
struct Screen {
    width: usize,
    height: usize,
    row: usize,
    data: Held,
}

// The bytes never change once macOS has made them, and any thread may read
// them and give them back.
unsafe impl Send for Screen {}
unsafe impl Sync for Screen {}

impl Screen {
    fn bytes(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(CFDataGetBytePtr(self.data.0), CFDataGetLength(self.data.0) as usize) }
    }
}

/// The picture of everything on screen. None when macOS gives none.
unsafe fn whole_screen(mac: &Mac) -> Result<Option<Screen>, String> {
    let image = Held((mac.capture)(mac.everything, ON_SCREEN_ONLY, NO_WINDOW, IMAGE_DEFAULT));
    if image.0.is_null() {
        return Ok(None);
    }
    let image_id = image.0 as Id;
    let (width, height, row) = ((mac.width)(image_id), (mac.height)(image_id), (mac.row)(image_id));
    let bits = (mac.pixel_bits)(image_id);
    let data = Held((mac.bytes)((mac.provider)(image_id)));
    if data.0.is_null() {
        return Err("macOS gave no bytes of the picture".to_string());
    }
    let screen = Screen { width, height, row, data };
    if bits != 32 {
        return Err(format!("the picture of the screen has {bits} bits a pixel, not 32"));
    }
    let needed = if height == 0 { 0 } else { row * (height - 1) + width * 4 };
    if screen.bytes().len() < needed {
        return Err("not enough image data".to_string());
    }
    Ok(Some(screen))
}

/// How many pixels a point is on the main screen, as a whole number
/// (NSScreen.mainScreen's backingScaleFactor).
unsafe fn main_screen_scale() -> Result<i64, String> {
    let class = objc_getClass(text!("NSScreen"));
    if class.is_null() {
        return Err("this macOS has no NSScreen".to_string());
    }
    let object: unsafe extern "C" fn(Id, Sel) -> Id = transmute(objc_msgSend as unsafe extern "C" fn());
    let number: unsafe extern "C" fn(Id, Sel) -> f64 = transmute(objc_msgSend as unsafe extern "C" fn());
    let pool = objc_autoreleasePoolPush();
    let screen = object(class, sel_registerName(text!("mainScreen")));
    let scale = if screen.is_null() { None } else { Some(number(screen, sel_registerName(text!("backingScaleFactor")))) };
    objc_autoreleasePoolPop(pool);
    scale.map(|scale| scale as i64).ok_or_else(|| "macOS names no main screen".to_string())
}

/// The rectangle (in pixels of the picture) cut out of it: its width, its
/// height and its bytes, 4 a pixel (red, green, blue, alpha). What lies
/// outside the picture is left empty.
fn cut(screen: &Screen, left: i64, top: i64, right: i64, bottom: i64) -> Result<(usize, usize, Vec<u8>), String> {
    if right < left {
        return Err("Coordinate 'right' is less than 'left'".to_string());
    }
    if bottom < top {
        return Err("Coordinate 'lower' is less than 'upper'".to_string());
    }
    let too_big = || "the rectangle is too big for a picture".to_string();
    let side = |from: i64, to: i64| to.checked_sub(from).and_then(|length| usize::try_from(length).ok());
    let (width, height) = (side(left, right).ok_or_else(too_big)?, side(top, bottom).ok_or_else(too_big)?);
    if width == 0 || height == 0 {
        return Err("cannot write empty image".to_string());
    }
    let size = width.checked_mul(height).and_then(|pixels| pixels.checked_mul(4)).ok_or_else(too_big)?;
    let mut pixels: Vec<u8> = Vec::new();
    pixels.try_reserve_exact(size).map_err(|_| too_big())?;
    pixels.resize(size, 0);
    let source = screen.bytes();
    let across = left.max(0)..right.min(i64::try_from(screen.width).unwrap_or(i64::MAX));
    let down = top.max(0)..bottom.min(i64::try_from(screen.height).unwrap_or(i64::MAX));
    if across.start < across.end {
        let count = (across.end - across.start) as usize * 4;
        for line in down {
            let from = line as usize * screen.row + across.start as usize * 4;
            let to = ((line - top) as usize * width + (across.start - left) as usize) * 4;
            for (pixel, seen) in pixels[to..to + count].chunks_exact_mut(4).zip(source[from..from + count].chunks_exact(4)) {
                pixel.copy_from_slice(&[seen[2], seen[1], seen[0], seen[3]]);
            }
        }
    }
    Ok((width, height, pixels))
}

/// Save the pixels (red, green, blue, alpha) as a PNG file, with macOS's own
/// PNG writer.
unsafe fn save_png(mac: &Mac, path: &[u8], width: usize, height: usize, pixels: &[u8]) -> Result<(), String> {
    let failed = || format!("could not save {}", String::from_utf8_lossy(path));
    let provider = Held((mac.provider_of)(null_mut(), pixels.as_ptr().cast(), pixels.len(), null()));
    let colours = Held((mac.colours)());
    if provider.0.is_null() || colours.0.is_null() {
        return Err(failed());
    }
    let image = Held((mac.image)(width, height, 8, 32, width * 4, colours.0 as Id, ALPHA_LAST, provider.0 as Id,
                                 null(), false, 0));
    let url = Held(CFURLCreateFromFileSystemRepresentation(null(), path.as_ptr(), path.len() as isize, 0));
    let png = Held(CFStringCreateWithCString(null(), text!("public.png"), UTF8));
    if image.0.is_null() || url.0.is_null() || png.0.is_null() {
        return Err(failed());
    }
    let file = Held((mac.file)(url.0 as Id, png.0 as Id, 1, null_mut()));
    if file.0.is_null() {
        return Err(failed());
    }
    (mac.add)(file.0 as Id, image.0 as Id, null_mut());
    if (mac.finish)(file.0 as Id) { Ok(()) } else { Err(failed()) }
}

/// The element's number for the file's name: "element" when the caller gives
/// none.
enum Index<'py> {
    Given(Bound<'py, PyAny>),
    Missing,
}

impl<'a, 'py> FromPyObject<'a, 'py> for Index<'py> {
    type Error = PyErr;

    fn extract(given: Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        Ok(Index::Given(given.to_owned()))
    }
}

fn log(py: Python<'_>, level: &str, line: &str) -> PyResult<()> {
    py.import("logging")?.call_method1("getLogger", (LOGGER,))?.call_method1(level, (line,))?;
    Ok(())
}

fn reply<'py>(py: Python<'py>, status: &str, message: &str, path: Option<&str>) -> PyResult<Bound<'py, PyDict>> {
    let reply = PyDict::new(py);
    reply.set_item("status", status)?;
    reply.set_item("action", "screenshot")?;
    reply.set_item("message", message)?;
    if let Some(path) = path {
        reply.set_item("path", path)?;
    }
    Ok(reply)
}

/// Capture and crop element screenshots on macOS.
#[pyclass(frozen, module = "AutoCua.agent_native.mac.controller.tool.screenshot")]
pub struct ScreenshotService {
    #[pyo3(get)]
    controller_service: Py<PyAny>,
    /// The folder the pictures are saved in (the shell tool's own folder).
    #[pyo3(get)]
    sandbox_workspace: Py<PyAny>,
}

#[pymethods]
impl ScreenshotService {
    #[new]
    #[pyo3(signature = (controller_service, sandbox_workspace = None))]
    fn new(py: Python<'_>, controller_service: Py<PyAny>, sandbox_workspace: Option<Py<PyAny>>) -> Self {
        ScreenshotService { controller_service, sandbox_workspace: sandbox_workspace.unwrap_or_else(|| py.None()) }
    }

    /// The picture of one element, saved as a PNG file. `rect` is the
    /// element's rectangle in points (.left, .top, .right, .bottom) and
    /// `index` its number, for the file's name. The reply has the status and
    /// the saved file's path.
    #[pyo3(signature = (rect, index = Index::Missing))]
    fn capture_element<'py>(&self, py: Python<'py>, rect: &Bound<'py, PyAny>, index: Index<'py>)
                            -> PyResult<Bound<'py, PyDict>> {
        match self.picture_of(py, rect, index) {
            Err(error) if error.is_instance_of::<PyException>(py) => {
                let why = error.value(py).str()?.to_string_lossy().into_owned();
                log(py, "error", &format!("Screenshot capture failed: {why}"))?;
                reply(py, "error", &format!("Screenshot failed: {why}"), None)
            }
            other => other,
        }
    }
}

impl ScreenshotService {
    fn picture_of<'py>(&self, py: Python<'py>, rect: &Bound<'py, PyAny>, index: Index<'py>)
                       -> PyResult<Bound<'py, PyDict>> {
        let taken = py.detach(|| unsafe {
            let mac = Mac::load()?;
            let Some(screen) = whole_screen(&mac)? else { return Ok(None) };
            Ok::<_, String>(Some((main_screen_scale()?, screen, mac)))
        });
        let Some((scale, screen, mac)) = taken.map_err(PyRuntimeError::new_err)? else {
            return reply(py, "error", "Failed to capture main display", None);
        };

        // The rectangle is in points: each side times the scale, as a whole
        // number of pixels (Python's own arithmetic, so any kind of number).
        let whole = py.import("builtins")?.getattr("int")?;
        let side = |name: &str| -> PyResult<i64> { whole.call1((rect.getattr(name)?.mul(scale)?,))?.extract() };
        let (left, top, right, bottom) = (side("left")?, side("top")?, side("right")?, side("bottom")?);
        let (width, height, pixels) = py.detach(|| cut(&screen, left, top, right, bottom)).map_err(PyRuntimeError::new_err)?;
        drop(screen);

        // Into the shell tool's folder, or onto the Desktop when there is none.
        let now = py.import("datetime")?.getattr("datetime")?.call_method0("now")?;
        let timestamp = now.call_method1("strftime", ("%Y-%m-%d_%H-%M-%S",))?;
        let index = match index {
            Index::Given(index) => index.str()?.to_string_lossy().into_owned(),
            Index::Missing => "element".to_string(),
        };
        let filename = format!("screenshot_{index}_{}.png", timestamp.str()?.to_string_lossy());
        let os = py.import("os")?;
        let path = py.import("pathlib")?.getattr("Path")?;
        let workspace = self.sandbox_workspace.bind(py);
        let folder = if workspace.is_truthy()? && os.getattr("path")?.call_method1("isdir", (workspace,))?.is_truthy()? {
            path.call1((workspace,))?
        } else {
            path.call_method0("home")?.div("Desktop")?
        };
        let save_path = folder.div(filename)?;
        let shown = save_path.str()?.to_string_lossy().into_owned();
        let file: Vec<u8> = os.call_method1("fsencode", (&save_path,))?.extract()?;

        // Python makes the file first: a folder that is not there, or one that
        // may not be written in, is told in Python's own words. A file that
        // was made and could not be filled is taken away again.
        let was_there = os.getattr("path")?.call_method1("exists", (&shown,))?.is_truthy()?;
        py.import("builtins")?.getattr("open")?.call1((&shown, "w+b"))?.call_method0("close")?;
        if let Err(why) = py.detach(|| unsafe { save_png(&mac, &file, width, height, &pixels) }) {
            if !was_there {
                let _ = os.call_method1("remove", (&shown,));
            }
            return Err(PyRuntimeError::new_err(why));
        }
        log(py, "info", &format!("Screenshot saved: {shown}"))?;
        reply(py, "success", &format!("Image saved at: {shown}"), Some(&shown))
    }
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<ScreenshotService>()
}
