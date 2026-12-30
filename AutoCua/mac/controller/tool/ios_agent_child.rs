//! The child process of one ios_agent run. Computer use's ios_agent tool
//! (ios_agent.rs beside this file) starts ios_agent_child.py by path, and
//! that file only calls main() here. main() runs the iOS agent on the real
//! phone the parent already connected and writes what it returned to
//! --result; the agent's tool-flow events and the phone's screens go to
//! events.jsonl and frame.jpg beside it, where the app shows them live
//! (_LiveView).
//!
//! The Rust copy of the runner ios_agent_child.py was. Its module is
//! AutoCua.mac.controller.tool.ios_agent_child (lib.rs makes it so), also in
//! sys.modules as AutoCua.agent_native.mac.controller.tool.ios_agent_child,
//! and it has the names the .py had, in the .py's order: its docstring, the
//! standard library modules it imported, FRAME_EDGE, FRAME_QUALITY, _LiveView
//! and main. (_HERE stays in the .py.) Python's own rules decide every
//! result, so they are called, not imitated: str(), type(), argparse,
//! faulthandler, json, base64, io, PIL, pathlib's Path and its `/`,
//! os.replace, the imports, the `with` blocks, `+=`, the comparisons and the
//! f-string.
//!
//! Every module global is read from this module at the moment it is used
//! (lib.rs's ios::controller::name), so a test or a caller that replaces one
//! (os, json, threading, sys, faulthandler, Path, FRAME_EDGE, _LiveView, ...)
//! is obeyed. A _LiveView keeps folder, frames and lock in its __dict__, in
//! that order, and its methods reach them and each other through the
//! instance, so a subclass that replaces one is obeyed.

use pyo3::ffi;
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyDict, PyTuple};

use crate::computer::{as_python_class, Handling};
use crate::ios::agent::iphone_use::service::with;
use crate::ios::controller::{self, caught, except_exception, fstring, import_from, text};
use crate::mac::NATIVE;

type Obj<'py> = Bound<'py, PyAny>;

/// A dict display, `{"key": value, ...}`, or the keywords of a call: a new
/// dict with the keys in the order written. A value is anything PyO3 turns
/// into a Python object (a &str is a str, a bool a bool, an i32 an int).
macro_rules! display {
    ($py:expr, {$($key:literal: $value:expr),* $(,)?}) => {{
        let built = PyDict::new($py);
        $(built.set_item($key, $value)?;)*
        built
    }};
}

/// The docstring ios_agent_child.py had when it was the runner, word for
/// word (the tool it names, tool/ios_agent.py, is ios_agent.rs now).
const MODULE_DOC: &str = "iOS Agent Child Runner\n\
======================\n\
Subprocess entry for one ios_agent run started by the main agent\n\
(tool/ios_agent.py spawns it; it is run BY PATH, never imported).\n\
\n\
It runs the iOS agent on the REAL phone the parent already connected, never a\n\
simulator: WDA answers on the cable forward's port (AutoCua_WDA_PORT, set by\n\
the parent before this imports the iOS package) and pymobiledevice3 points at\n\
the phone (PYMOBILEDEVICE3_UDID). It never opens or closes the phone session\n\
itself: a second session would kill the parent's.\n\
\n\
Not AutoCua/ios/agent/__main__.py: that one is the parallel SIMULATOR runner\n\
and marks the device as a simulator.\n\
\n\
The process_request result dict is always written to --result.\n\
\n\
The app shows the run live, in its box in the main agent's chat: the agent's\n\
tool-flow events and the phone's screens go to events.jsonl and frame.jpg next\n\
to --result (the run's folder), where the main agent's controller reads them.\n\
\n\
Exit codes: 0 = agent returned (any status), 1 = crash, 130 = Ctrl+C.\n";

/// _LiveView's docstring, as Python 3.13 keeps it (indents taken out).
const CLASS_DOC: &str = "The run's live view, written for the app (controller/view.py reads it):\n\
each tool-flow event as one JSON line in events.jsonl, and each screen,\n\
made small, as frame.jpg plus a line saying a new one is there. The same\n\
as universal_tool/browser_agent_child's.\n\
\n\
Both are the agent's callbacks, so every call catches everything: the run\n\
never fails over its live view. Nothing goes to stdout, which is agent.log,\n\
the main agent's error report.";

/// This module, as registered: its globals are read from it at run time.
static MODULE: PyOnceLock<Py<PyModule>> = PyOnceLock::new();

fn module(py: Python<'_>) -> PyResult<Bound<'_, PyModule>> {
    MODULE
        .get_or_try_init(py, || py.import(format!("{NATIVE}.controller.tool.ios_agent_child")).map(Bound::unbind))
        .map(|m| m.bind(py).clone())
}

/// One of this module's globals (or a builtin), read now (lib.rs's
/// controller::name: a missing one is NameError, naming the name).
fn name<'py>(py: Python<'py>, wanted: &str) -> PyResult<Obj<'py>> {
    controller::name(&module(py)?, wanted)
}

fn none(py: Python<'_>) -> Obj<'_> {
    py.None().into_bound(py)
}

/// Runs `body` while `e` (when there is one) is the exception being
/// handled, as an except or a finally block runs. An error the body raises
/// is made into its exception before `e` stops being handled, so one PyO3
/// makes lazily gets `e` as its __context__ too, as any raise inside the
/// block does in Python. (The same as ios/controller/view.rs's, kept here.)
fn handling<'py, T>(py: Python<'py>, e: Option<&PyErr>, body: impl FnOnce() -> PyResult<T>) -> PyResult<T> {
    let _handling = e.map(|e| Handling::new(py, e));
    let done = body();
    if let Err(raised) = &done {
        raised.value(py);
    }
    done
}

/// `try: <tried> except Exception: pass`. Exception is read from this module
/// while the error is being handled, as Python reads it there, and what does
/// not match it (a KeyboardInterrupt, a SystemExit) goes through.
fn except_exception_pass(py: Python<'_>, tried: PyResult<()>) -> PyResult<()> {
    match tried {
        Ok(()) => Ok(()),
        Err(e) => except_exception(&module(py)?, e, |_| Ok(())),
    }
}

/// `value += other`, as Python runs it: PyNumber_InPlaceAdd, so an object's
/// own __iadd__ is used where it has one.
fn inplace_add<'py>(value: &Obj<'py>, other: &Obj<'py>) -> PyResult<Obj<'py>> {
    // SAFETY: two live objects, with the GIL held; a new reference, or NULL
    // with the error set.
    unsafe { Bound::from_owned_ptr_or_err(value.py(), ffi::PyNumber_InPlaceAdd(value.as_ptr(), other.as_ptr())) }
}

// ---------------------------------------------------------------------------
// _LiveView
// ---------------------------------------------------------------------------

// The run's live view. A plain comment: register() gives the class its
// docstring, the .py's.
#[pyclass(frozen, dict, weakref, subclass, name = "_LiveView")]
pub struct LiveView;

#[pymethods]
impl LiveView {
    // A bare instance, as object.__new__ gave: __init__ fills it in.
    #[new]
    #[pyo3(signature = (*_args, **_kwargs), text_signature = "(folder)")]
    fn new(_args: &Bound<'_, PyTuple>, _kwargs: Option<&Bound<'_, PyDict>>) -> Self {
        LiveView
    }

    // The .py's __init__(self, folder: Path), which had no docstring.
    #[pyo3(signature = (folder))]
    fn __init__(slf: &Bound<'_, Self>, folder: &Bound<'_, PyAny>) -> PyResult<()> {
        slf.setattr("folder", folder)?;
        slf.setattr("frames", 0)?;
        slf.setattr("lock", name(slf.py(), "threading")?.getattr("Lock")?.call0()?)?;
        Ok(())
    }

    /// tool_callback: run_start, turn, received, running, error or run_end
    #[pyo3(signature = (event, payload = None))]
    fn flow(slf: &Bound<'_, Self>, event: &Bound<'_, PyAny>, payload: Option<&Bound<'_, PyAny>>) -> PyResult<()> {
        let py = slf.py();
        let tried = (|| -> PyResult<()> {
            // PyO3 gives a payload of None as Rust's None: `payload is None`.
            let p = match payload {
                None => none(py),
                Some(payload) => {
                    let dumps = name(py, "json")?.getattr("dumps")?;
                    dumps.call((payload,), Some(&display!(py, {"ensure_ascii": false})))?
                }
            };
            with(&slf.getattr("lock")?, |_| {
                let write = slf.getattr("_write")?;
                let ev = name(py, "str")?.call1((event,))?;
                write.call1((display!(py, {"k": "flow", "ev": ev, "p": p}),))?;
                Ok(())
            })?;
            Ok(())
        })();
        except_exception_pass(py, tried)
    }

    /// frontend_callback: the phone's full-size screen of a scan, as base64 PNG
    fn frame(slf: &Bound<'_, Self>, image_b64: &Bound<'_, PyAny>) -> PyResult<()> {
        let py = slf.py();
        let tried = (|| -> PyResult<()> {
            // from PIL import Image, each call, as the .py did.
            let image_module = import_from(&module(py)?, "PIL", &["Image"])?.remove(0);
            let open = image_module.getattr("open")?;
            let bytes_io = name(py, "io")?.getattr("BytesIO")?;
            let b64decode = name(py, "base64")?.getattr("b64decode")?;
            let mut image = open.call1((bytes_io.call1((b64decode.call1((image_b64,))?,))?,))?;
            let thumbnail = image.getattr("thumbnail")?;
            let edge = PyTuple::new(py, [name(py, "FRAME_EDGE")?, name(py, "FRAME_EDGE")?])?;
            thumbnail.call1((edge,))?;
            if image.getattr("mode")?.ne("RGB")? {
                image = image.call_method1("convert", ("RGB",))?;
            }
            with(&slf.getattr("lock")?, |_| {
                // Written whole, then swapped in: the app never reads half a picture
                let tmp = slf.getattr("folder")?.div("frame.tmp")?;
                let save = image.getattr("save")?;
                save.call((&tmp,), Some(&display!(py, {"format": "JPEG", "quality": name(py, "FRAME_QUALITY")?})))?;
                let replace = name(py, "os")?.getattr("replace")?;
                replace.call1((&tmp, slf.getattr("folder")?.div("frame.jpg")?))?;
                let frames = slf.getattr("frames")?;
                slf.setattr("frames", inplace_add(&frames, &1i32.into_pyobject(py)?.into_any())?)?;
                let write = slf.getattr("_write")?;
                write.call1((display!(py, {"k": "frame", "n": slf.getattr("frames")?}),))?;
                Ok(())
            })?;
            Ok(())
        })();
        except_exception_pass(py, tried)
    }

    // One line of events.jsonl. No docstring, as in the .py.
    fn _write(slf: &Bound<'_, Self>, row: &Bound<'_, PyAny>) -> PyResult<()> {
        let py = slf.py();
        let open = name(py, "open")?;
        let f = open.call1((slf.getattr("folder")?.div("events.jsonl")?, "ab"))?;
        with(&f, |f| {
            let write = f.getattr("write")?;
            let line = name(py, "json")?.getattr("dumps")?.call1((row,))?.add("\n")?;
            write.call1((line.call_method1("encode", ("utf-8",))?,))?;
            Ok(())
        })?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// main
// ---------------------------------------------------------------------------

/// How the try block's error was handled: by `except KeyboardInterrupt`, or
/// by `except Exception as e` with the result it made.
enum Caught<'py> {
    Interrupted,
    Failed(Obj<'py>),
}

/// main's try block, up to the result it gives. The names it binds
/// (active_target, AgentService, live, agent, task, line) go into `kept`, in
/// the order main's frame held them: Python keeps them in the frame until
/// main ends, through the except and finally blocks too, and so does main
/// here.
fn try_block<'py>(py: Python<'py>, args: &Obj<'py>, kept: &mut Vec<Obj<'py>>) -> PyResult<Obj<'py>> {
    // The run begins in 2 to 3 s. If the start hangs, every thread's stack
    // goes to this log after 15 s, so it says where it waited (the parent
    // starts the child again at 20 s, ios_agent.rs START_SEC).
    name(py, "faulthandler")?.getattr("dump_traceback_later")?.call1((15,))?;
    // The real phone, never a simulator: open_app lists the installed apps
    // with pymobiledevice3 for hardware (simctl only for a simulator).
    let active_target = import_from(&module(py)?, "AutoCua.ios_connector.session", &["active_target"])?.remove(0);
    kept.push(active_target.clone());
    let update = active_target.getattr("update")?;
    let udid = name(py, "os")?.getattr("environ")?.call_method1("get", ("PYMOBILEDEVICE3_UDID",))?;
    update.call1((display!(py, {"kind": "hardware", "udid": udid}),))?;

    let agent_service =
        import_from(&module(py)?, "AutoCua.ios.agent.iphone_use.service", &["AgentService"])?.remove(0);
    kept.push(agent_service.clone());

    // Only these two: web_callback and shell_callback add sleeps, and
    // token_callback would move the main agent's memory bar
    let live = if args.getattr("result")?.is_truthy()? {
        let live_view = name(py, "_LiveView")?;
        let path = name(py, "Path")?.call1((args.getattr("result")?,))?;
        live_view.call1((path.call_method0("resolve")?.getattr("parent")?,))?
    } else {
        none(py)
    };
    kept.push(live.clone());

    // `live` is asked for its truth once for each callback.
    let provider = args.getattr("provider")?;
    let model = args.getattr("model")?;
    let speed = args.getattr("speed")?;
    let tool_callback = if live.is_truthy()? { live.getattr("flow")? } else { none(py) };
    let frontend_callback = if live.is_truthy()? { live.getattr("frame")? } else { none(py) };
    let kwargs = display!(py, {
        "provider": provider,
        "model": model,
        "speed": speed,
        "tool_callback": tool_callback,
        "frontend_callback": frontend_callback,
    });
    let agent = agent_service.call((), Some(&kwargs))?;
    kept.push(agent.clone());
    name(py, "faulthandler")?.getattr("cancel_dump_traceback_later")?.call0()?;
    let mut task = args.getattr("task")?;
    let task_slot = kept.len();
    kept.push(task.clone());
    if args.getattr("standby")?.is_truthy()? {
        // Started when the phone came online (ios_agent.rs), so the run
        // begins the moment the main agent sends its task. No line: the
        // request ended without one.
        let line = name(py, "sys")?.getattr("stdin")?.call_method0("readline")?;
        kept.push(line.clone());
        task = if line.call_method0("strip")?.is_truthy()? {
            name(py, "json")?.getattr("loads")?.call1((&line,))?.get_item("task")?
        } else {
            none(py)
        };
        // `task` bound again: the frame lets its first value go.
        kept[task_slot] = task.clone();
    }
    if task.is_none() {
        Ok(display!(py, {"status": "stopped", "message": "no task came"}).into_any())
    } else {
        agent.call_method1("process_request", (&task,))
    }
}

/// main's finally block: the result, whatever it is, written to --result.
/// An OSError (the module's OSError, read while it is being handled) is
/// dropped; anything else goes on. `path` stays in main's frame, so it goes
/// into `kept` too.
fn write_result<'py>(py: Python<'py>, args: &Obj<'py>, result: &Obj<'py>, kept: &mut Vec<Obj<'py>>) -> PyResult<()> {
    if !args.getattr("result")?.is_truthy()? {
        return Ok(());
    }
    let written = (|| -> PyResult<()> {
        let path = name(py, "Path")?.call1((args.getattr("result")?,))?;
        kept.push(path.clone());
        let mkdir = path.getattr("parent")?.getattr("mkdir")?;
        mkdir.call((), Some(&display!(py, {"parents": true, "exist_ok": true})))?;
        let write_text = path.getattr("write_text")?;
        let dumps = name(py, "json")?.getattr("dumps")?;
        let text = dumps.call((result,), Some(&display!(py, {"indent": 2, "ensure_ascii": false})))?;
        write_text.call((text,), Some(&display!(py, {"encoding": "utf-8"})))?;
        Ok(())
    })();
    match written {
        Ok(()) => Ok(()),
        Err(e) => {
            if handling(py, Some(&e), || caught(py, &e, &name(py, "OSError")?))? {
                Ok(())
            } else {
                Err(e)
            }
        }
    }
}

// The .py's main(), which had no docstring: the arguments, the agent's run,
// the result written, then sys.exit with the exit code.
#[pyfunction]
#[pyo3(name = "main")]
fn run_main<'py>(py: Python<'py>) -> PyResult<()> {
    // No prog: argparse takes it from sys.argv[0], ios_agent_child.py.
    let parser = name(py, "argparse")?.getattr("ArgumentParser")?;
    let parser = parser.call(
        (),
        Some(&display!(py, {"description": "One ios_agent run (spawned by tool/ios_agent.py)"})),
    )?;
    let add = parser.getattr("add_argument")?;
    add.call(("--task",), Some(&display!(py, {"type": name(py, "str")?, "default": none(py), "help": "The task to run"})))?;
    let add = parser.getattr("add_argument")?;
    add.call(
        ("--standby",),
        Some(&display!(py, {
            "action": "store_true",
            "help": "Get ready first, then read the task as one JSON line on stdin",
        })),
    )?;
    let add = parser.getattr("add_argument")?;
    add.call(("--provider",), Some(&display!(py, {"type": name(py, "str")?, "required": true, "help": "LLM provider"})))?;
    let add = parser.getattr("add_argument")?;
    add.call(("--model",), Some(&display!(py, {"type": name(py, "str")?, "required": true, "help": "LLM model name"})))?;
    let add = parser.getattr("add_argument")?;
    add.call(("--speed",), Some(&display!(py, {"type": name(py, "str")?, "default": none(py), "help": "\"quality\" or \"fast\""})))?;
    let add = parser.getattr("add_argument")?;
    add.call(
        ("--result",),
        Some(&display!(py, {
            "type": name(py, "str")?,
            "default": none(py),
            "help": "Path to write the result JSON when complete",
        })),
    )?;
    let args = parser.call_method0("parse_args")?;
    if args.getattr("task")?.is_none() && !args.getattr("standby")?.is_truthy()? {
        parser.call_method1("error", ("--task is required",))?;
    }

    let mut result = display!(py, {"status": "error", "message": "child crashed before the agent returned"}).into_any();
    let mut exit_code = 1;
    let mut kept: Vec<Obj<'py>> = Vec::new();
    // try: ... except KeyboardInterrupt: ... except Exception as e: ...
    // What is still being raised once the except blocks are done (nothing
    // matched, or a handler raised) is `in_flight`: the finally block runs
    // while it is handled, and then it goes on.
    let in_flight = match try_block(py, &args, &mut kept) {
        Ok(returned) => {
            result = returned;
            exit_code = 0;
            None
        }
        Err(e) => {
            let handled = handling(py, Some(&e), || -> PyResult<Option<Caught<'py>>> {
                if caught(py, &e, &name(py, "KeyboardInterrupt")?)? {
                    return Ok(Some(Caught::Interrupted));
                }
                // the result file is the error channel
                if caught(py, &e, &name(py, "Exception")?)? {
                    let kind = name(py, "type")?.call1((e.value(py),))?.getattr("__name__")?;
                    let message = fstring(py, &[&kind, &text(py, ": "), e.value(py).as_any()])?;
                    return Ok(Some(Caught::Failed(display!(py, {"status": "error", "message": message}).into_any())));
                }
                Ok(None)
            });
            match handled {
                Ok(Some(Caught::Interrupted)) => {
                    result = display!(py, {"status": "stopped", "message": "interrupted (Ctrl+C)"}).into_any();
                    exit_code = 130;
                    None
                }
                Ok(Some(Caught::Failed(failed))) => {
                    result = failed;
                    None
                }
                Ok(None) => Some(e),
                Err(raised) => Some(raised),
            }
        }
    };
    let ended = (|| -> PyResult<()> {
        // finally: an error it raises takes the place of the one in flight.
        handling(py, in_flight.as_ref(), || write_result(py, &args, &result, &mut kept))?;
        if let Some(e) = in_flight {
            return Err(e);
        }
        name(py, "sys")?.call_method1("exit", (exit_code,))?;
        Ok(())
    })();
    // main's names go when main ends, in the order its frame held them and
    // let them go: parser, args, result, then the try block's and the
    // finally block's. So what the agent returned goes before the agent.
    drop((parser, args, result, kept));
    ended
}

// ---------------------------------------------------------------------------
// Its part of the module
// ---------------------------------------------------------------------------

/// Fills the module that takes the place of the runner ios_agent_child.py
/// was: its docstring and its names in the .py's order, the standard library
/// modules it imported included (imported here, as the other light ones are).
///
/// `m` carries Python's name for the module (lib.rs makes it so), which the
/// class and the function then report as their __module__.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = m.py();
    let python_name = m.name()?;
    m.setattr("__doc__", MODULE_DOC)?;
    m.add("sys", py.import("sys")?)?;
    m.add("Path", py.import("pathlib")?.getattr("Path")?)?;
    for name in ["argparse", "base64", "faulthandler", "io", "json", "os", "threading"] {
        m.add(name, py.import(name)?)?;
    }
    // The phone's screen as the app gets it: its longest side in px, and JPEG quality
    m.add("FRAME_EDGE", 900)?;
    m.add("FRAME_QUALITY", 70)?;
    m.add_class::<LiveView>()?;
    let class = py.get_type::<LiveView>();
    as_python_class(&class, &python_name)?;
    class.setattr("__doc__", CLASS_DOC)?;
    // What Python 3.13 gave the class statement: its line in the .py and the
    // attributes its methods set through self, sorted.
    if py.version_info() >= (3, 13) {
        class.setattr("__firstlineno__", 45)?;
        class.setattr("__static_attributes__", ("folder", "frames", "lock"))?;
    }
    m.add_function(pyo3::wrap_pyfunction!(run_main, m)?)?;
    let _ = MODULE.set(py, m.clone().unbind());
    Ok(())
}
