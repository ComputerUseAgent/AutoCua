//! hotkey: the Mac agent's keyboard shortcuts ("cmd+c", "f2",
//! "command+shift+s"), sent through pynput (Quartz CGEvent under the hood).
//! pynput resolves keycodes from the system keyboard layout, so there is no
//! hardcoded table. The controller (mac/controller/view.py) calls
//! HotkeyService.send for the `hotkey` tool, and the desktop app calls
//! _get_keyboard on its main thread at start (Carbon needs the main queue).
//!
//! The Rust copy of hotkey/service.py. Python imports it under its old
//! dotted name, AutoCua.mac.controller.hotkey.service (hotkey/__init__.py
//! points that name here), and gets the same names in the same order, the
//! same class, replies and log records. Python's own rules decide every
//! result, so they are called, not imitated: str's lower, replace and split,
//! len, `in`, truthiness, the for loops, reversed, list's append and pop,
//! the f-strings and str().
//!
//! Loading the extension imports nothing of pynput. hotkey/__init__.py binds
//! the names service.py imported (logging, time, and Controller, Key and
//! KeyCode from pynput.keyboard) on this module when the package is first
//! imported, as the .py did then, and calls _build, which runs the rest of
//! service.py's lines in their order: the logger, _keyboard, _get_keyboard,
//! _SPECIAL_KEYS, _MODIFIER_NAMES, _resolve_key and the class.
//!
//! Every module global is read from this module at the moment it is used,
//! so a test or a caller that replaces one (time, logger, Controller,
//! _keyboard, _SPECIAL_KEYS, _resolve_key, ...) is obeyed. An instance keeps
//! `stop_event` in its __dict__, as a Python instance does, and send reaches
//! it through the instance.

use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyDict, PyList, PyString, PyTuple};

use crate::computer::as_python_class;
use crate::ios::controller::{self, dict, except_exception, fstring, log, text};
use crate::mac::NATIVE;
use crate::memory_compression::{format_value, join_str};

type Obj<'py> = Bound<'py, PyAny>;

/// The class's docstring.
const CLASS_DOC: &str = "Service for sending keyboard shortcuts via pynput.";

/// The line of `class HotkeyService:` in service.py.
const CLASS_LINE: i32 = 52;

/// _SPECIAL_KEYS: name -> the attribute of pynput's Key, for modifiers and
/// special keys, in service.py's order.
const SPECIAL_KEYS: [(&str, &str); 34] = [
    ("cmd", "cmd"),
    ("command", "cmd"),
    ("shift", "shift"),
    ("option", "alt"),
    ("opt", "alt"),
    ("control", "ctrl"),
    ("return", "enter"),
    ("enter", "enter"),
    ("tab", "tab"),
    ("space", "space"),
    ("backspace", "backspace"),
    ("delete", "delete"),
    ("escape", "esc"),
    ("esc", "esc"),
    ("up", "up"),
    ("down", "down"),
    ("left", "left"),
    ("right", "right"),
    ("home", "home"),
    ("end", "end"),
    ("pageup", "page_up"),
    ("pagedown", "page_down"),
    ("f1", "f1"),
    ("f2", "f2"),
    ("f3", "f3"),
    ("f4", "f4"),
    ("f5", "f5"),
    ("f6", "f6"),
    ("f7", "f7"),
    ("f8", "f8"),
    ("f9", "f9"),
    ("f10", "f10"),
    ("f11", "f11"),
    ("f12", "f12"),
];

/// _MODIFIER_NAMES as service.py wrote it, a set display: Python builds it,
/// so it is the set the .py's line made.
const MODIFIER_NAMES: &std::ffi::CStr = c"{\"cmd\", \"command\", \"shift\", \"option\", \"opt\", \"control\"}";

/// This module, as registered: its globals are read from it at run time.
static MODULE: PyOnceLock<Py<PyModule>> = PyOnceLock::new();

fn module(py: Python<'_>) -> PyResult<Bound<'_, PyModule>> {
    MODULE
        .get_or_try_init(py, || py.import(format!("{NATIVE}.controller.hotkey.service")).map(Bound::unbind))
        .map(|m| m.bind(py).clone())
}

/// One of this module's globals (or a builtin), read now (lib.rs's
/// controller::name: a missing one is NameError, naming the name).
fn g<'py>(py: Python<'py>, wanted: &str) -> PyResult<Obj<'py>> {
    controller::name(&module(py)?, wanted)
}

/// `key = value` at the top of service.py, or under `global`: the module's
/// own dict takes it.
fn store<'py>(m: &Bound<'py, PyModule>, key: &str, value: impl IntoPyObject<'py>) -> PyResult<()> {
    m.dict().set_item(PyString::intern(m.py(), key), value)
}

/// `time.sleep(<seconds>)`: time read from the module, then its sleep.
fn sleep(py: Python<'_>, seconds: f64) -> PyResult<()> {
    g(py, "time")?.getattr("sleep")?.call1((seconds,))?;
    Ok(())
}

/// One of send's replies: {"status": ..., "action": "hotkey", "shortcut":
/// shortcut}, then "message" when there is one, in the .py's order.
fn reply<'py>(py: Python<'py>, status: &str, shortcut: &Obj<'py>, message: Option<&Obj<'py>>) -> PyResult<Obj<'py>> {
    let row = dict(py, &[("status", &text(py, status)), ("action", &text(py, "hotkey")), ("shortcut", shortcut)])?;
    if let Some(message) = message {
        row.set_item("message", message)?;
    }
    Ok(row.into_any())
}

// The .py's _get_keyboard, which had no docstring: the one pynput Controller,
// made the first time it is asked for and kept in _keyboard.
#[pyfunction]
#[pyo3(name = "_get_keyboard")]
fn get_keyboard(py: Python<'_>) -> PyResult<Obj<'_>> {
    if g(py, "_keyboard")?.is_none() {
        let made = g(py, "Controller")?.call0()?;
        store(&module(py)?, "_keyboard", made)?;
    }
    g(py, "_keyboard")
}

/// Resolve a key name to a pynput Key or KeyCode.
#[pyfunction]
#[pyo3(name = "_resolve_key")]
fn resolve_key<'py>(py: Python<'py>, name: &Obj<'py>) -> PyResult<Obj<'py>> {
    if g(py, "_SPECIAL_KEYS")?.contains(name)? {
        return g(py, "_SPECIAL_KEYS")?.get_item(name);
    }
    if g(py, "len")?.call1((name,))?.eq(1)? {
        return g(py, "KeyCode")?.getattr("from_char")?.call1((name,));
    }
    Ok(py.None().into_bound(py))
}

// ---------------------------------------------------------------------------
// HotkeyService
// ---------------------------------------------------------------------------

// Service for sending keyboard shortcuts via pynput. A plain comment:
// _build gives the class its docstring, the .py's.
#[pyclass(frozen, dict, weakref, subclass)]
pub struct HotkeyService;

#[pymethods]
impl HotkeyService {
    // A bare instance, as object.__new__ gave: __init__ fills it in.
    #[new]
    #[pyo3(signature = (*_args, **_kwargs), text_signature = "(stop_event=None)")]
    fn new(_args: &Bound<'_, PyTuple>, _kwargs: Option<&Bound<'_, PyDict>>) -> Self {
        HotkeyService
    }

    // The .py's __init__(self, stop_event=None), which had no docstring.
    #[pyo3(signature = (stop_event = None))]
    fn __init__(slf: &Bound<'_, Self>, stop_event: Option<&Bound<'_, PyAny>>) -> PyResult<()> {
        // PyO3 gives a stop_event of None as Rust's None.
        match stop_event {
            Some(stop_event) => slf.setattr("stop_event", stop_event),
            None => slf.setattr("stop_event", slf.py().None()),
        }
    }

    #[doc = "\nSend a keyboard shortcut.\n\nArgs:\n    shortcut: Keyboard shortcut (e.g., \"cmd+c\", \"f2\", \"command+shift+s\")\n              Max 3 keys combined with \"+\".\n\nReturns:\n    dict: Result of shortcut execution.\n"]
    fn send<'py>(slf: &Bound<'py, Self>, shortcut: &Obj<'py>) -> PyResult<Obj<'py>> {
        let py = slf.py();
        let sent = (|| -> PyResult<Obj<'py>> {
            if slf.getattr("stop_event")?.is_truthy()? && slf.getattr("stop_event")?.call_method0("is_set")?.is_truthy()? {
                return reply(py, "stopped", shortcut, Some(&text(py, "Stopped by user")));
            }

            let normalized = shortcut.call_method0("lower")?.call_method1("replace", (" ", ""))?;
            let parts = normalized.call_method1("split", ("+",))?;

            if g(py, "len")?.call1((&parts,))?.gt(3)? {
                let count = g(py, "len")?.call1((&parts,))?;
                let message = fstring(py, &[&text(py, "Maximum 3 keys allowed, got "), &count])?;
                return reply(py, "error", shortcut, Some(&message));
            }

            // Split modifiers from final key
            let modifiers = PyList::empty(py).into_any();
            let mut last = py.None().into_bound(py);
            for p in parts.try_iter()? {
                let p = p?;
                if g(py, "_MODIFIER_NAMES")?.contains(&p)? {
                    let resolved = g(py, "_resolve_key")?.call1((&p,))?;
                    if resolved.is_truthy()? {
                        modifiers.call_method1("append", (resolved,))?;
                    }
                } else {
                    last = g(py, "_resolve_key")?.call1((&p,))?;
                    if last.is_none() {
                        let message = fstring(py, &[&text(py, "Unknown key: '"), &p, &text(py, "'")])?;
                        return reply(py, "error", shortcut, Some(&message));
                    }
                }
            }

            // Solo key (e.g. just "escape", "f5")
            if last.is_none() && !modifiers.is_truthy()? {
                return reply(py, "error", shortcut, Some(&text(py, "No key found in combo")));
            }

            if last.is_none() {
                // Single modifier sent alone: treat last as the key
                last = modifiers.call_method0("pop")?;
            }

            // Press modifiers down, tap final key, release modifiers
            let kb = g(py, "_get_keyboard")?.call0()?;
            for m in modifiers.try_iter()? {
                let m = m?;
                kb.getattr("press")?.call1((m,))?;
                sleep(py, 0.02)?;
            }

            kb.getattr("press")?.call1((&last,))?;
            sleep(py, 0.05)?;
            kb.getattr("release")?.call1((&last,))?;

            for m in g(py, "reversed")?.call1((&modifiers,))?.try_iter()? {
                let m = m?;
                kb.getattr("release")?.call1((m,))?;
                sleep(py, 0.02)?;
            }

            log(&module(py)?, "info", || fstring(py, &[&text(py, "Sent shortcut: "), shortcut]))?;

            reply(py, "success", shortcut, None)
        })();
        match sent {
            Ok(row) => Ok(row),
            // except Exception as e:
            Err(e) => except_exception(&module(py)?, e, |e| {
                // f"Error sending shortcut {shortcut}: {str(e)}": each value
                // is formatted as it is reached, so the shortcut's turn comes
                // before str(e) is called.
                log(&module(py)?, "error", || {
                    let head = text(py, "Error sending shortcut ");
                    let shown = format_value(shortcut, "")?;
                    let colon = text(py, ": ");
                    let words = g(py, "str")?.call1((e.value(py),))?;
                    let words = format_value(&words, "")?;
                    Ok(join_str(py, &[&head, shown.as_any(), &colon, words.as_any()])?.into_any())
                })?;
                let message = g(py, "str")?.call1((e.value(py),))?;
                reply(py, "error", shortcut, Some(&message))
            }),
        }
    }
}

// ---------------------------------------------------------------------------
// The lines of service.py, in order
// ---------------------------------------------------------------------------

/// Runs the lines of service.py after its import lines, in their order, and
/// binds what each one makes on the module. The loader calls it once, right
/// after it binds the imported names, and then deletes it.
#[pyfunction]
#[pyo3(pass_module, name = "_build")]
fn build(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = m.py();
    // logger = logging.getLogger(__name__)
    let get_logger = g(py, "logging")?.getattr("getLogger")?;
    store(m, "logger", get_logger.call1((g(py, "__name__")?,))?)?;

    store(m, "_keyboard", py.None())?;
    store(m, "_get_keyboard", wrap_pyfunction!(get_keyboard, m)?)?;

    // Name -> pynput Key for modifiers and special keys
    let special = PyDict::new(py);
    for (name, key) in SPECIAL_KEYS {
        special.set_item(name, g(py, "Key")?.getattr(key)?)?;
    }
    store(m, "_SPECIAL_KEYS", special)?;

    // Keys that count as modifiers (held down around the final key)
    store(m, "_MODIFIER_NAMES", py.eval(MODIFIER_NAMES, Some(&PyDict::new(py)), None)?)?;

    store(m, "_resolve_key", wrap_pyfunction!(resolve_key, m)?)?;

    // class HotkeyService:
    store(m, "HotkeyService", py.get_type::<HotkeyService>())?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Its part of the module
// ---------------------------------------------------------------------------

/// Fills the module that takes service.py's place with _build, which the
/// loader calls once it has bound the import lines' names (see the top of
/// this file), and makes the class look like the one service.py made.
/// service.py had no docstring, and neither has the module.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = m.py();
    let python_name = m.name()?;
    m.add_function(wrap_pyfunction!(build, m)?)?;
    let class = py.get_type::<HotkeyService>();
    as_python_class(&class, &python_name)?;
    class.setattr("__doc__", CLASS_DOC)?;
    // What Python 3.13 gave the class statement: its line in service.py and
    // the attributes its methods set through self.
    if py.version_info() >= (3, 13) {
        class.setattr("__firstlineno__", CLASS_LINE)?;
        class.setattr("__static_attributes__", ("stop_event",))?;
    }
    let _ = MODULE.set(py, m.clone().unbind());
    Ok(())
}
