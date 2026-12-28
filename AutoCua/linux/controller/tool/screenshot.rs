//! screenshot: Linux's `screenshot` tool, the picture of one element saved
//! as a PNG file (linux/controller/view.py uses it). It was screenshot.py.
//!
//! The scanner's own capture gives one picture of the whole screen
//! (linux/tree/element.py: the desktop's Screenshot portal, which works on
//! Wayland too). The element's rectangle is cut out of it. The rectangle is
//! in logical pixels, in the same space the scanner drew its boxes in: the
//! screen's corner is taken off first (it is not zero when a monitor sits
//! left of or above the main one), and each side is then multiplied by the
//! capture's scale (HiDPI), the same arithmetic as the scanner's own. The
//! piece is saved as screenshot_<element>_<date>_<time>.png in the shell
//! tool's folder, on the Desktop when there is no such folder, or else in
//! the home folder, and the reply names the file.
//!
//! The capture is the scanner's and the cut and the PNG are Pillow's, as
//! they were, so the file is the same one byte for byte. They are asked for
//! when a screenshot is taken: this extension is also loaded by programs
//! that never take a picture (the coder, the browser agent), and those do
//! not load them.

use pyo3::exceptions::PyException;
use pyo3::intern;
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyDict, PyString, PyTuple};

/// The name the tool's log lines go under (what the Python file's was).
const LOGGER: &str = "AutoCua.linux.controller.tool.screenshot";
/// The scanner: its get_screen and take_screenshot.
const SCANNER: &str = "AutoCua.linux.tree.element";

/// What the Python file had by its import lines: found at the first
/// screenshot and kept, so a screenshot costs no more than it did.
struct Parts {
    scanner: Py<PyModule>,
    builtins: Py<PyModule>,
    datetime: Py<PyModule>,
    pathlib: Py<PyModule>,
    os: Py<PyModule>,
}

static PARTS: PyOnceLock<Parts> = PyOnceLock::new();
static LOG: PyOnceLock<Py<PyAny>> = PyOnceLock::new();

fn parts(py: Python<'_>) -> PyResult<&'static Parts> {
    PARTS.get_or_try_init(py, || {
        Ok(Parts {
            scanner: py.import(SCANNER)?.unbind(),
            builtins: py.import("builtins")?.unbind(),
            datetime: py.import("datetime")?.unbind(),
            pathlib: py.import("pathlib")?.unbind(),
            os: py.import("os")?.unbind(),
        })
    })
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

/// A line with its `{}` filled as Python fills it (its own format), so an
/// element's number or an error reads as it did, whatever kind of thing it is.
fn said<'py>(py: Python<'py>, line: &Bound<'py, PyString>, with: impl IntoPyObject<'py>) -> PyResult<Bound<'py, PyAny>> {
    line.call_method1(intern!(py, "format"), (with,))
}

fn log(py: Python<'_>, level: &Bound<'_, PyString>, line: &Bound<'_, PyAny>) -> PyResult<()> {
    let logger = LOG.get_or_try_init(py, || py.import("logging")?.call_method1("getLogger", (LOGGER,)).map(Bound::unbind))?;
    logger.bind(py).call_method1(level, (line,))?;
    Ok(())
}

fn reply<'py>(py: Python<'py>, status: &Bound<'py, PyString>, message: impl IntoPyObject<'py>, path: Option<&Bound<'py, PyAny>>)
              -> PyResult<Bound<'py, PyDict>> {
    let reply = PyDict::new(py);
    reply.set_item(intern!(py, "status"), status)?;
    reply.set_item(intern!(py, "action"), intern!(py, "screenshot"))?;
    reply.set_item(intern!(py, "message"), message)?;
    if let Some(path) = path {
        reply.set_item(intern!(py, "path"), path)?;
    }
    Ok(reply)
}

/// Capture and crop element screenshots on Linux.
#[pyclass(frozen, module = "AutoCua.agent_native.linux.controller.tool.screenshot")]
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
    /// element's rectangle in logical pixels (.left, .top, .right, .bottom)
    /// and `index` its number, for the file's name. The reply has the status
    /// and the saved file's path.
    #[pyo3(signature = (rect, index = Index::Missing))]
    fn capture_element<'py>(&self, py: Python<'py>, rect: &Bound<'py, PyAny>, index: Index<'py>)
                            -> PyResult<Bound<'py, PyDict>> {
        match self.picture_of(py, rect, index) {
            Err(error) if error.is_instance_of::<PyException>(py) => {
                let why = error.value(py);
                log(py, intern!(py, "error"), &said(py, intern!(py, "Screenshot capture failed: {}"), why)?)?;
                reply(py, intern!(py, "error"), said(py, intern!(py, "Screenshot failed: {}"), why.str()?)?, None)
            }
            other => other,
        }
    }
}

impl ScreenshotService {
    fn picture_of<'py>(&self, py: Python<'py>, rect: &Bound<'py, PyAny>, index: Index<'py>)
                       -> PyResult<Bound<'py, PyDict>> {
        let parts = parts(py)?;
        let scanner = parts.scanner.bind(py);
        let screen = scanner.getattr(intern!(py, "get_screen"))?.call0()?;
        let (picture, scale): (Bound<'py, PyAny>, Bound<'py, PyAny>) =
            scanner.getattr(intern!(py, "take_screenshot"))?.call1((&screen,))?.extract()?;
        if picture.is_none() {
            return reply(
                py,
                intern!(py, "error"),
                intern!(py, "Failed to capture the screen (portal capture denied or unavailable)"),
                None,
            );
        }

        // The rectangle is in logical pixels: the screen's corner off each
        // side, times the scale, as a whole number of captured pixels
        // (Python's own arithmetic, so any kind of number).
        let (corner_x, corner_y) = (screen.get_item(intern!(py, "x"))?, screen.get_item(intern!(py, "y"))?);
        let whole = parts.builtins.bind(py).getattr(intern!(py, "int"))?;
        let side = |name: &Bound<'py, PyString>, corner: &Bound<'py, PyAny>| whole.call1((rect.getattr(name)?.sub(corner)?.mul(&scale)?,));
        let cut = PyTuple::new(
            py,
            [
                side(intern!(py, "left"), &corner_x)?,
                side(intern!(py, "top"), &corner_y)?,
                side(intern!(py, "right"), &corner_x)?,
                side(intern!(py, "bottom"), &corner_y)?,
            ],
        )?;
        let piece = picture.call_method1(intern!(py, "crop"), (cut,))?;

        // Into the shell tool's folder, or onto the Desktop, or the home
        // folder when there is neither.
        let now = parts.datetime.bind(py).getattr(intern!(py, "datetime"))?.call_method0(intern!(py, "now"))?;
        let timestamp = now.call_method1(intern!(py, "strftime"), (intern!(py, "%Y-%m-%d_%H-%M-%S"),))?;
        let index = match index {
            Index::Given(index) => index,
            Index::Missing => intern!(py, "element").clone().into_any(),
        };
        let filename = intern!(py, "screenshot_{}_{}.png").call_method1(intern!(py, "format"), (index, timestamp))?;
        let path = parts.pathlib.bind(py).getattr(intern!(py, "Path"))?;
        let workspace = self.sandbox_workspace.bind(py);
        let home = intern!(py, "home");
        let folder = if workspace.is_truthy()?
            && parts.os.bind(py).getattr(intern!(py, "path"))?.call_method1(intern!(py, "isdir"), (workspace,))?.is_truthy()?
        {
            path.call1((workspace,))?
        } else if path.call_method0(home)?.div(intern!(py, "Desktop"))?.call_method0(intern!(py, "is_dir"))?.is_truthy()? {
            path.call_method0(home)?.div(intern!(py, "Desktop"))?
        } else {
            path.call_method0(home)?
        };
        // The file's path as text, said the same way in the file's name for
        // Pillow, in the log line and in the reply.
        let shown = folder.div(filename)?.str()?;

        piece.call_method1(intern!(py, "save"), (&shown, intern!(py, "PNG")))?;
        log(py, intern!(py, "info"), &intern!(py, "Screenshot saved: ").add(&shown)?)?;
        reply(py, intern!(py, "success"), intern!(py, "Image saved at: ").add(&shown)?, Some(shown.as_any()))
    }
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<ScreenshotService>()
}
