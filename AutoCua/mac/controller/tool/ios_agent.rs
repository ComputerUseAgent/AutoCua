//! ios_agent: computer use's ios_agent sub-agent tool, on a Mac. PhoneLink is
//! one request's phone connection (checking, then online or offline, with
//! the phone window and a standby child once the phone answers); start,
//! outcome and stop are the runs, each a child process (ios_agent_child.py)
//! in a run folder of its own.
//!
//! The Rust copy of mac/controller/tool/ios_agent.py. Python imports it
//! under its old dotted name, AutoCua.mac.controller.tool.ios_agent (the
//! tool package's __init__.py points that name here on first use), and finds
//! the same names in the same order, with the same values, return values,
//! errors, prints, log lines and calls. Python's own rules decide every
//! result, so they are called, not imitated: Path, subprocess, os, json, the
//! builtins, the str, dict and list methods, the operators and the
//! f-strings.
//!
//! ios_agent.py did its work when it was imported; here that is two steps.
//! register() gives the module its docstring and _build. Then the loader
//! binds what ios_agent.py's import lines bound (atexit, json, os, shutil,
//! socket, subprocess, sys, threading, time, urllib, uuid, Path, data_root,
//! IS_COMPILED, _PROVIDER_ENV_KEY) and calls _build(), which runs the rest of
//! ios_agent.py's lines in their order: the constants, IOSAgentError,
//! `_links` and `_runs`, stop_all and its atexit.register, each function
//! where its def was, and the class. The __file__-based constants are made
//! from the extension's folder and mac/controller/tool/ios_agent.py with the
//! module's own Path, so they come out as they did.
//!
//! Every global a line reads (subprocess, time, _runs, TIMEOUT_SEC, len,
//! str, ...) is read from this module at that moment, as Python reads a
//! global, so a caller or a test that replaces one is obeyed. A function-level
//! import is done by Python's import when its line runs, every time. The
//! class keeps its attributes in its __dict__, and its methods reach them and
//! each other through the instance, so a subclass that replaces one is
//! obeyed. An error is raised the way Python's raise statement raises it, so
//! the error being handled at that moment becomes its __context__.

use std::sync::atomic::{AtomicBool, Ordering};

use pyo3::exceptions::{PyRuntimeError, PyStopIteration, PyValueError};
use pyo3::ffi;
use pyo3::prelude::*;
use pyo3::pyclass::CompareOp;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyBool, PyBytes, PyDict, PyIterator, PyList, PyString, PyTuple, PyType};

use crate::computer::{as_python_class, Handling};
use crate::ios::agent::iphone_use::service::with;
use crate::ios::controller::{self, caught, import_from, now, only_self, unbound_local};
use crate::memory_compression::{format_value, join_str};

type Obj<'py> = Bound<'py, PyAny>;

/// ios_agent.py's docstring.
const MODULE_DOC: &str = "The iOS agent as a sub-agent of the main agent, on the person's REAL iPhone
or iPad, plugged into this Mac by cable, or on the Wi-Fi when the desktop
app's Wireless / Wired toggle says Wireless. Never a simulator.

Two halves:

PhoneLink: the request's phone connection. The moment the main agent starts
a request, it looks for a paired phone plugged in by USB (or, with the app's
toggle on Wireless, one on the Wi-Fi, through Xcode: the connector's WIRELESS;
a terminal run keeps the cable) and connects it in the background, with the
same session a \"mobile use, ios\" hardware run uses
(ios_connector/session.py). Meanwhile ios_agent's slot in <sub_agents>
reads `connecting`. Once the phone answers, it reads `empty`, and that is all:
no window yet. No phone plugged in, or no answer by the end of the connect,
and it reads `offline`. The end of the request lets the phone go.

The phone window (utils/sim_view) opens only when a task is first
delegated to the phone: \"iPhone connected\" shimmering on the gradient, then
the live screen. It stays for the rest of the request.

The runs: `sub_agent {\"agent_type\": \"ios_agent\"}` starts the iOS agent on a
task and returns at once; the controller polls `outcome` until the run is
over. Each run is a subprocess (ios_agent_child.py), because the iOS
AgentService constructor deletes CWD-relative conversation/, debug/ and
raw_reasoning/ (the main agent's LIVE folders), so the child gets a working
directory of its own. The child only talks to the phone this process
connected: it never opens a session itself, since a second activate() would
kill this one's cable forward.

macOS only: pairing a phone needs Xcode.
";

/// IOSAgentError's docstring.
const ERROR_DOC: &str = "ios_agent could not be started.";

/// PhoneLink's docstring.
const LINK_DOC: &str = "One request's phone connection: \"checking\", then \"online\" or \"offline\".";

/// The lines of ios_agent.py the two class statements are on: each class's
/// __firstlineno__ from Python 3.13.
const ERROR_LINE: i32 = 84;
const LINK_LINE: i32 = 196;

/// What PhoneLink's methods set through self, sorted: the class's
/// __static_attributes__ from Python 3.13.
const STATIC_ATTRIBUTES: [&str; 16] = [
    "_busy",
    "_deadline",
    "_link",
    "_lock",
    "_model",
    "_owns",
    "_released",
    "_standby",
    "_standby_for",
    "_state",
    "_window",
    "_window_started",
    "name",
    "reason",
    "udid",
    "window",
];

/// _TASK_TEMPLATE.
const TASK_TEMPLATE: &str = "{task}

How to finish:
- Your final `done` call's value is the report the main agent receives, and it is all it receives. State what you did, the result with the exact values and names that matter, what the screen shows at the end, and anything you could not do.
";

/// Where the phone session lives: every function-level import of it runs
/// when its line runs.
const SESSION: &str = "AutoCua.ios_connector.session";

/// This module, as registered: its globals are read from it at run time.
static MODULE: PyOnceLock<Py<PyModule>> = PyOnceLock::new();

fn module(py: Python<'_>) -> PyResult<Bound<'_, PyModule>> {
    MODULE
        .get_or_try_init(py, || py.import(format!("{}.controller.tool.ios_agent", crate::mac::NATIVE)).map(Bound::unbind))
        .map(|m| m.bind(py).clone())
}

// ---------------------------------------------------------------------------
// Python's statements (the shared ones in lib.rs's ios::controller, given
// this module)
// ---------------------------------------------------------------------------

/// One of this module's globals (or a builtin), read now, as Python reads a
/// global name. A missing one is Python's NameError, naming the name.
fn g<'py>(py: Python<'py>, wanted: &str) -> PyResult<Obj<'py>> {
    controller::name(&module(py)?, wanted)
}

/// `raise <kind>(<message>)`: the global `kind` read first, then the
/// message made, then the error made and raised, in Python's order.
fn throw<'py>(py: Python<'py>, kind: &str, message: impl FnOnce() -> PyResult<Obj<'py>>) -> PyErr {
    match module(py) {
        Ok(m) => controller::throw(&m, kind, message),
        Err(e) => e,
    }
}

/// An `except Exception:` block: `body` runs while `e` is being handled,
/// with Exception read from this module as Python reads it there. What does
/// not match passes on untouched.
fn except_exception<T>(py: Python<'_>, e: PyErr, body: impl FnOnce(&PyErr) -> PyResult<T>) -> PyResult<T> {
    controller::except_exception(&module(py)?, e, body)
}

/// An `except <kinds>:` block: `kinds` (a class, or a tuple of them) is
/// made while `e` is being handled, as Python reads it at that moment, then
/// `body` runs when `e` matches. What does not match passes on untouched.
fn except_kinds<'py, T>(
    py: Python<'py>,
    e: PyErr,
    kinds: impl FnOnce() -> PyResult<Obj<'py>>,
    body: impl FnOnce(&PyErr) -> PyResult<T>,
) -> PyResult<T> {
    let _handling = Handling::new(py, &e);
    let kinds = kinds().map_err(|raised| now(py, raised))?;
    if !caught(py, &e, &kinds)? {
        return Err(e);
    }
    body(&e).map_err(|raised| now(py, raised))
}

/// A `finally:` block: `body` runs after `tried`, whatever it gave. After
/// an error it runs while that error is being handled, and the error goes on
/// once the block is over, unless the block raised one of its own.
fn finally<T>(py: Python<'_>, tried: PyResult<T>, body: impl FnOnce() -> PyResult<()>) -> PyResult<T> {
    match tried {
        Ok(value) => {
            body()?;
            Ok(value)
        }
        Err(e) => {
            let _handling = Handling::new(py, &e);
            body().map_err(|raised| now(py, raised))?;
            Err(e)
        }
    }
}

/// `(<a>, <b>)` of two globals, as an except clause's tuple reads them.
fn pair_of<'py>(py: Python<'py>, a: &str, b: &str) -> PyResult<Obj<'py>> {
    let first = g(py, a)?;
    let second = g(py, b)?;
    Ok(PyTuple::new(py, [first, second])?.into_any())
}

/// `from <from> import <wanted>, ...`, run when the line runs.
fn imported<'py, const N: usize>(py: Python<'py>, from: &str, wanted: [&str; N]) -> PyResult<[Obj<'py>; N]> {
    let names = import_from(&module(py)?, from, &wanted)?;
    names
        .try_into()
        .map_err(|_| PyRuntimeError::new_err("from-import gave the wrong count of names"))
}

/// A str constant.
fn lit<'py>(py: Python<'py>, value: &str) -> Obj<'py> {
    PyString::new(py, value).into_any()
}

fn none(py: Python<'_>) -> Obj<'_> {
    py.None().into_bound(py)
}

fn int(py: Python<'_>, value: i64) -> PyResult<Obj<'_>> {
    Ok(value.into_pyobject(py)?.into_any())
}

fn boolean(py: Python<'_>, value: bool) -> Obj<'_> {
    PyBool::new(py, value).to_owned().into_any()
}

/// `a or b`: a when it is true, else b, made only then.
fn or<'py>(a: Obj<'py>, b: impl FnOnce() -> PyResult<Obj<'py>>) -> PyResult<Obj<'py>> {
    if a.is_truthy()? {
        Ok(a)
    } else {
        b()
    }
}

/// `a == b` in an `if`: Python's == on the two, then the truth of the answer.
fn eq<'py>(a: &Obj<'py>, b: impl IntoPyObject<'py>) -> PyResult<bool> {
    a.rich_compare(b, CompareOp::Eq)?.is_truthy()
}

/// `a != b` in an `if`.
fn ne<'py>(a: &Obj<'py>, b: impl IntoPyObject<'py>) -> PyResult<bool> {
    a.rich_compare(b, CompareOp::Ne)?.is_truthy()
}

/// The keyword part of a call, in the order given.
fn kwargs<'py>(py: Python<'py>, items: &[(&str, &Obj<'py>)]) -> PyResult<Bound<'py, PyDict>> {
    controller::dict(py, items)
}

/// `value[start:stop]`, as Python's slice syntax takes it: a slice of the
/// two (None for one left out), then value[that slice].
fn slice<'py>(value: &Obj<'py>, start: Option<&Obj<'py>>, stop: Option<&Obj<'py>>) -> PyResult<Obj<'py>> {
    let py = value.py();
    let nothing = none(py);
    let start = start.unwrap_or(&nothing);
    let stop = stop.unwrap_or(&nothing);
    // SAFETY: live objects; a new reference, or NULL with the error set.
    let range = unsafe {
        Bound::from_owned_ptr_or_err(py, ffi::PySlice_New(start.as_ptr(), stop.as_ptr(), std::ptr::null_mut()))
    }?;
    value.get_item(range)
}

/// `value += other`: Python's in-place add.
fn add_in_place<'py>(value: &Obj<'py>, other: &Obj<'py>) -> PyResult<Obj<'py>> {
    // SAFETY: live objects; a new reference, or NULL with the error set.
    unsafe { Bound::from_owned_ptr_or_err(value.py(), ffi::PyNumber_InPlaceAdd(value.as_ptr(), other.as_ptr())) }
}

/// Whether a comprehension or a generator takes iter() a second time of the
/// iterator it loops over: Python 3.13's code does, 3.12's and 3.14's loop
/// over it as it is.
fn iter_again(py: Python<'_>) -> bool {
    let version = py.version_info();
    version >= (3, 13) && version < (3, 14)
}

/// What a list comprehension loops over: iter() of `source`, then on Python
/// 3.13 iter() of that again.
fn comprehension<'py>(source: &Obj<'py>) -> PyResult<Bound<'py, PyIterator>> {
    let items = source.try_iter()?;
    if iter_again(source.py()) {
        return items.try_iter();
    }
    Ok(items)
}

/// `time.monotonic()`: time read from this module, then its monotonic, then
/// the call.
fn monotonic(py: Python<'_>) -> PyResult<Obj<'_>> {
    g(py, "time")?.getattr("monotonic")?.call0()
}

/// `time.sleep(<seconds>)`: time.sleep looked up first, then the seconds
/// made. Python's own sleep lets the GIL go while it waits.
fn sleep<'py>(py: Python<'py>, seconds: impl FnOnce() -> PyResult<Obj<'py>>) -> PyResult<()> {
    let sleep = g(py, "time")?.getattr("sleep")?;
    sleep.call1((seconds()?,))?;
    Ok(())
}

/// `_log(<line>)`: the global _log looked up first, then the line made.
fn log<'py>(py: Python<'py>, line: impl FnOnce() -> PyResult<Obj<'py>>) -> PyResult<()> {
    let log = g(py, "_log")?;
    log.call1((line()?,))?;
    Ok(())
}

/// A local as a line reads it: its value, or Python's UnboundLocalError when
/// no line has set it yet (a `with` whose lock swallowed an error goes on
/// with the names its block had not reached).
fn local<'a, 'py>(py: Python<'py>, value: &'a Option<Obj<'py>>, name: &str) -> PyResult<&'a Obj<'py>> {
    value.as_ref().ok_or_else(|| unbound_local(py, name))
}

/// An argument as the call gave it, or Missing when the call left it out
/// and the default Python's def bound applies.
enum Given<'py> {
    Value(Obj<'py>),
    Missing,
}

impl<'py> FromPyObject<'_, 'py> for Given<'py> {
    type Error = PyErr;

    fn extract(obj: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        Ok(Given::Value(obj.to_owned()))
    }
}

/// An f-string, made as Python makes one: each {value} is formatted the
/// moment it is reached (format(value, "")), and the pieces are joined at
/// the end.
struct Fmt<'py> {
    py: Python<'py>,
    pieces: Vec<Obj<'py>>,
}

impl<'py> Fmt<'py> {
    fn new(py: Python<'py>) -> Self {
        Fmt { py, pieces: Vec::new() }
    }

    /// A literal part.
    fn s(mut self, part: &str) -> Self {
        self.pieces.push(lit(self.py, part));
        self
    }

    /// A {value} part.
    fn v(mut self, value: &Obj<'py>) -> PyResult<Self> {
        self.pieces.push(format_value(value, "")?.into_any());
        Ok(self)
    }

    /// A {value:spec} part.
    fn spec(mut self, value: &Obj<'py>, spec: &str) -> PyResult<Self> {
        self.pieces.push(format_value(value, spec)?.into_any());
        Ok(self)
    }

    fn done(self) -> PyResult<Obj<'py>> {
        let pieces: Vec<&Obj<'py>> = self.pieces.iter().collect();
        Ok(join_str(self.py, &pieces)?.into_any())
    }
}

/// `with self._lock:` around `body`: Some(answer) when the block ran to its
/// end (or left it with a return), None when the lock's __exit__ swallowed
/// an error the block raised, so the lines after the block run.
fn locked<'py, T>(slf: &Obj<'py>, body: impl FnOnce() -> PyResult<T>) -> PyResult<Option<T>> {
    let lock = slf.getattr("_lock")?;
    with(&lock, |_| body())
}

// ---------------------------------------------------------------------------
// The generator expressions
// ---------------------------------------------------------------------------

// The generator expressions of _reason, _connect and start, run as Python
// runs one (as vault/service.rs runs its own). Made holding iter() of what
// it loops over, on Python 3.13 its first step takes iter() of that again,
// as that version's generator code does; then it runs its body one value per
// next(). A StopIteration from its own body comes out as RuntimeError (PEP
// 479), and once it has ended or failed it gives nothing more. It shows
// itself as Python showed that generator. A plain comment: a doc comment
// would give the class a docstring, and a generator has none.
#[pyclass(frozen, name = "generator", module = "builtins")]
struct Genexpr {
    body: Body,
    /// iter() of what it loops over, made when the generator was made.
    given: Py<PyIterator>,
    /// iter() of `given` on Python 3.13, taken when the generator first runs.
    items: PyOnceLock<Py<PyIterator>>,
    /// The generator has ended or failed.
    done: AtomicBool,
    /// A step is running.
    running: AtomicBool,
}

/// Which generator expression a Genexpr runs, with the variable it reads
/// from the function that made it.
enum Body {
    /// _reason's `(str(p) for p in (d.get("error"), d.get("hint")) if p)`.
    Shown,
    /// _connect's `(d.get("name") for d in paired_devices() if d.get("udid") == self.udid)`.
    Named { link: Py<PyAny> },
    /// start's `(r["subprocess"].poll() is None for r in _runs)`.
    Working,
}

impl Genexpr {
    /// The generator made: iter() of `source` taken now.
    fn made<'py>(source: &Obj<'py>, body: Body) -> PyResult<Bound<'py, Genexpr>> {
        let given = source.try_iter()?;
        let generator = Genexpr {
            body,
            given: given.unbind(),
            items: PyOnceLock::new(),
            done: AtomicBool::new(false),
            running: AtomicBool::new(false),
        };
        Bound::new(source.py(), generator)
    }

    /// The body for one item: Some(value) to give it, None to go on.
    fn step<'py>(&self, item: Obj<'py>) -> PyResult<Option<Obj<'py>>> {
        let py = item.py();
        match &self.body {
            Body::Shown => {
                if !item.is_truthy()? {
                    return Ok(None);
                }
                let str_ = g(py, "str")?;
                Ok(Some(str_.call1((item,))?))
            }
            Body::Named { link } => {
                let udid = item.call_method1("get", ("udid",))?;
                if !eq(&udid, link.bind(py).getattr("udid")?)? {
                    return Ok(None);
                }
                Ok(Some(item.call_method1("get", ("name",))?))
            }
            Body::Working => {
                let running = item.get_item("subprocess")?.call_method0("poll")?.is_none();
                Ok(Some(boolean(py, running)))
            }
        }
    }

    /// The function that made it, as its __qualname__ names the generator.
    fn qualname(&self) -> &'static str {
        match self.body {
            Body::Shown => "_reason.<locals>.<genexpr>",
            Body::Named { .. } => "PhoneLink._connect.<locals>.<genexpr>",
            Body::Working => "start.<locals>.<genexpr>",
        }
    }
}

#[pymethods]
impl Genexpr {
    fn __iter__<'py>(slf: &Bound<'py, Self>) -> Bound<'py, Self> {
        slf.clone()
    }

    fn __next__<'py>(slf: &Bound<'py, Self>) -> PyResult<Option<Obj<'py>>> {
        let py = slf.py();
        let me = slf.get();
        if me.running.load(Ordering::SeqCst) {
            return Err(now(py, PyValueError::new_err("generator already executing")));
        }
        if me.done.load(Ordering::SeqCst) {
            return Ok(None);
        }
        me.running.store(true, Ordering::SeqCst);
        let step = (|| -> PyResult<Option<Obj<'py>>> {
            let items = if iter_again(py) {
                let again = || me.given.bind(py).as_any().try_iter().map(Bound::unbind);
                me.items.get_or_try_init(py, again)?.bind(py).clone()
            } else {
                me.given.bind(py).clone()
            };
            for item in items {
                if let Some(value) = me.step(item?)? {
                    return Ok(Some(value));
                }
            }
            Ok(None)
        })();
        me.running.store(false, Ordering::SeqCst);
        match step {
            Ok(Some(value)) => Ok(Some(value)),
            Ok(None) => {
                me.done.store(true, Ordering::SeqCst);
                Ok(None)
            }
            Err(e) => {
                me.done.store(true, Ordering::SeqCst);
                if !e.is_instance_of::<PyStopIteration>(py) {
                    return Err(e);
                }
                let error = py.get_type::<PyRuntimeError>().call1(("generator raised StopIteration",))?;
                error.setattr("__cause__", e.value(py))?;
                error.setattr("__context__", e.value(py))?;
                Err(PyErr::from_value(error))
            }
        }
    }

    fn __repr__(slf: &Bound<'_, Self>) -> String {
        format!("<generator object {} at {:p}>", slf.get().qualname(), slf.as_ptr())
    }
}

// ---------------------------------------------------------------------------
// stop_all, _reason, _priority, _log, _close_window, _stream_up, _device_model
// ---------------------------------------------------------------------------

#[pyfunction]
#[doc = "Quitting mid-run must not leave the phone driven or held: the run acts\n\
on the phone and calls the model with nobody left to report to, and a\n\
held session keeps \"Automation Running\" on the phone.\n\n\
Runs at exit, and from the app window's closing event too, because not\n\
every quit runs atexit: Cmd+Q on macOS leaves through NSApplication\n\
terminate:, which calls C exit()."]
fn stop_all(py: Python<'_>) -> PyResult<()> {
    // for run in list(_runs):
    let list = g(py, "list")?;
    let runs = list.call1((g(py, "_runs")?,))?;
    for run in runs.try_iter()? {
        let run = run?;
        let stopped = (|| -> PyResult<()> {
            g(py, "stop")?.call1((&run,))?;
            Ok(())
        })();
        if let Err(e) = stopped {
            except_exception(py, e, |_| Ok(()))?;
        }
    }
    // for link in list(_links):
    let list = g(py, "list")?;
    let links = list.call1((g(py, "_links")?,))?;
    for link in links.try_iter()? {
        let link = link?;
        if let Err(e) = link.call_method0("release") {
            except_exception(py, e, |_| Ok(()))?;
        }
    }
    // A released link keeps its session warm for the next request: not now.
    let ended = (|| -> PyResult<()> {
        let [wda_session] = imported(py, SESSION, ["wda_session"])?;
        wda_session.call_method0("end_warm")?;
        Ok(())
    })();
    if let Err(e) = ended {
        except_exception(py, e, |_| Ok(()))?;
    }
    Ok(())
}

#[pyfunction]
#[pyo3(name = "_reason")]
#[doc = "The session's own words for why it could not connect (error + hint)."]
fn reason_of<'py>(py: Python<'py>, d: Obj<'py>) -> PyResult<Obj<'py>> {
    if !controller::isinstance(&module(py)?, &d, "dict")? {
        return Ok(lit(py, ""));
    }
    // " - ".join(str(p) for p in (d.get("error"), d.get("hint")) if p)
    let join = lit(py, " - ").getattr("join")?;
    let error = d.call_method1("get", ("error",))?;
    let hint = d.call_method1("get", ("hint",))?;
    let parts = PyTuple::new(py, [error, hint])?;
    let shown = Genexpr::made(parts.as_any(), Body::Shown)?;
    join.call1((shown,))
}

#[pyfunction]
#[pyo3(name = "_priority")]
#[doc = "\"background\" when macOS has this process (and so every helper it\n\
starts) at background priority, App Nap's doing when the app's window is\n\
covered: a busy Mac then starves the phone's helpers. \"normal\" otherwise."]
fn priority<'py>(py: Python<'py>) -> PyResult<Obj<'py>> {
    if ne(&g(py, "sys")?.getattr("platform")?, "darwin")? {
        return Ok(lit(py, "normal"));
    }
    let read = (|| -> PyResult<Obj<'py>> {
        // PRIO_DARWIN_PROCESS, PRIO_DARWIN_BG
        g(py, "os")?.getattr("getpriority")?.call1((4, 0))?.bitand(0x1000)
    })();
    let bg = match read {
        Ok(bg) => bg,
        Err(e) => return except_kinds(py, e, || g(py, "OSError"), |_| Ok(lit(py, "unknown"))),
    };
    Ok(lit(py, if bg.is_truthy()? { "BACKGROUND (App Nap)" } else { "normal" }))
}

#[pyfunction]
#[pyo3(name = "_log")]
#[doc = "What the phone link did and why, in ios_agent/phone_link.log under the\n\
data folder (and on stdout). The main agent only ever sees \"online\" or\n\
\"offline\": without this, a failed connect leaves no trace anywhere."]
fn log_line<'py>(py: Python<'py>, msg: Obj<'py>) -> PyResult<()> {
    // line = f"{time.strftime('%H:%M:%S')} {msg}"
    let stamp = g(py, "time")?.getattr("strftime")?.call1(("%H:%M:%S",))?;
    let line = Fmt::new(py).v(&stamp)?.s(" ").v(&msg)?.done()?;
    // print(f"[ios_agent] {line}", flush=True)
    let print = g(py, "print")?;
    let shown = Fmt::new(py).s("[ios_agent] ").v(&line)?.done()?;
    print.call((shown,), Some(&kwargs(py, &[("flush", &boolean(py, true))])?))?;
    let wrote = (|| -> PyResult<()> {
        // path = data_root() / "ios_agent" / "phone_link.log"
        let path = g(py, "data_root")?.call0()?.div("ios_agent")?.div("phone_link.log")?;
        // path.parent.mkdir(parents=True, exist_ok=True)
        let mkdir = path.getattr("parent")?.getattr("mkdir")?;
        let yes = boolean(py, true);
        mkdir.call((), Some(&kwargs(py, &[("parents", &yes), ("exist_ok", &yes)])?))?;
        // with open(path, "a", encoding="utf-8") as f:
        //     f.write(line + "\n")
        let open = g(py, "open")?;
        let file = open.call((&path, "a"), Some(&kwargs(py, &[("encoding", &lit(py, "utf-8"))])?))?;
        with(&file, |f| -> PyResult<()> {
            let write = f.getattr("write")?;
            write.call1((line.add("\n")?,))?;
            Ok(())
        })?;
        Ok(())
    })();
    match wrote {
        Ok(()) => Ok(()),
        Err(e) => except_exception(py, e, |_| Ok(())),
    }
}

#[pyfunction]
#[pyo3(name = "_close_window")]
fn close_window<'py>(py: Python<'py>, win: Obj<'py>) -> PyResult<()> {
    if win.is_none() {
        return Ok(());
    }
    let closed = (|| -> PyResult<()> {
        let [close_view] = imported(py, "AutoCua.utils.sim_view", ["close_view"])?;
        close_view.call1((&win,))?;
        Ok(())
    })();
    match closed {
        Ok(()) => Ok(()),
        Err(e) => except_exception(py, e, |_| Ok(())),
    }
}

#[pyfunction]
#[pyo3(name = "_stream_up")]
#[doc = "Wait until the phone's screen stream sends its first bytes, so the\n\
window shows the phone the moment it appears."]
fn stream_up<'py>(py: Python<'py>, port: Obj<'py>, timeout: Obj<'py>) -> PyResult<bool> {
    // end = time.monotonic() + timeout
    let end = monotonic(py)?.add(&timeout)?;
    // while time.monotonic() < end:
    while monotonic(py)?.rich_compare(&end, CompareOp::Lt)?.is_truthy()? {
        let tried = (|| -> PyResult<bool> {
            // with socket.create_connection(("127.0.0.1", port), timeout=2) as s:
            let connect = g(py, "socket")?.getattr("create_connection")?;
            let address = PyTuple::new(py, [lit(py, "127.0.0.1"), port.clone()])?;
            let connection = connect.call((address,), Some(&kwargs(py, &[("timeout", &int(py, 2)?)])?))?;
            let answered = with(&connection, |s| -> PyResult<bool> {
                s.call_method1("sendall", (PyBytes::new(py, b"GET / HTTP/1.0\r\n\r\n"),))?;
                s.call_method1("settimeout", (3,))?;
                s.call_method1("recv", (1024,))?.is_truthy()
            })?;
            Ok(answered == Some(true))
        })();
        match tried {
            Ok(true) => return Ok(true),
            Ok(false) => {}
            Err(e) => except_kinds(py, e, || g(py, "OSError"), |_| Ok(()))?,
        }
        sleep(py, || Ok(0.5f64.into_pyobject(py)?.into_any()))?;
    }
    Ok(false)
}

#[pyfunction]
#[pyo3(name = "_device_model")]
#[doc = "\"iPhone\" or \"iPad\", from the phone itself. WDA's device info needs no\n\
session, so asking never disturbs one."]
fn device_model<'py>(py: Python<'py>) -> PyResult<Obj<'py>> {
    let asked = (|| -> PyResult<Obj<'py>> {
        let [wda_port] = imported(py, SESSION, ["WDA_PORT"])?;
        // with urllib.request.urlopen(f"http://127.0.0.1:{WDA_PORT}/wda/device/info", timeout=3) as r:
        let urlopen = g(py, "urllib")?.getattr("request")?.getattr("urlopen")?;
        let address = Fmt::new(py).s("http://127.0.0.1:").v(&wda_port)?.s("/wda/device/info").done()?;
        let answer = urlopen.call((address,), Some(&kwargs(py, &[("timeout", &int(py, 3)?)])?))?;
        let value = with(&answer, |r| -> PyResult<Obj<'py>> {
            // value = json.loads(r.read().decode("utf-8")).get("value") or {}
            let loads = g(py, "json")?.getattr("loads")?;
            let text = r.call_method0("read")?.call_method1("decode", ("utf-8",))?;
            or(loads.call1((text,))?.call_method1("get", ("value",))?, || Ok(PyDict::new(py).into_any()))
        })?;
        // return str(value.get("model") or "").strip()
        let str_ = g(py, "str")?;
        let model = or(local(py, &value, "value")?.call_method1("get", ("model",))?, || Ok(lit(py, "")))?;
        str_.call1((model,))?.call_method0("strip")
    })();
    match asked {
        Ok(model) => Ok(model),
        Err(e) => except_exception(py, e, |_| Ok(lit(py, ""))),
    }
}

// ---------------------------------------------------------------------------
// PhoneLink
// ---------------------------------------------------------------------------

// One request's phone connection (its docstring is set in register()).
#[pyclass(frozen, dict, weakref, subclass)]
pub struct PhoneLink;

/// `self._fail(<reason>)`: the method looked up first, then the reason made.
fn fail<'py>(slf: &Obj<'py>, reason: impl FnOnce() -> PyResult<Obj<'py>>) -> PyResult<()> {
    let method = slf.getattr("_fail")?;
    method.call1((reason()?,))?;
    Ok(())
}

/// `child, self._standby = self._standby, None` under the lock: the standby
/// taken. A lock that swallowed an error before `child` was set leaves it
/// unbound.
fn take_child<'py>(slf: &Obj<'py>) -> PyResult<Obj<'py>> {
    let py = slf.py();
    let mut child = None;
    locked(slf, || -> PyResult<()> {
        child = Some(slf.getattr("_standby")?);
        slf.setattr("_standby", py.None())
    })?;
    child.ok_or_else(|| unbound_local(py, "child"))
}

/// `threading.Thread(target=self.<method>, daemon=True).start()`: Thread
/// read from the module's threading first, then the bound method.
fn start_thread(slf: &Obj<'_>, method: &str) -> PyResult<()> {
    let py = slf.py();
    let thread = g(py, "threading")?.getattr("Thread")?;
    let target = slf.getattr(method)?;
    let started = thread.call((), Some(&kwargs(py, &[("target", &target), ("daemon", &boolean(py, true))])?))?;
    started.call_method0("start")?;
    Ok(())
}

#[pymethods]
impl PhoneLink {
    /// A bare instance, as object.__new__ gave: __init__ fills it in.
    #[new]
    #[pyo3(signature = (*_args, **_kwargs), text_signature = "()")]
    fn new(_args: &Bound<'_, PyTuple>, _kwargs: Option<&Bound<'_, PyDict>>) -> Self {
        PhoneLink
    }

    #[pyo3(signature = (*args, **kwargs))]
    fn __init__(slf: &Bound<'_, Self>, args: &Bound<'_, PyTuple>, kwargs: Option<&Bound<'_, PyDict>>) -> PyResult<()> {
        let py = slf.py();
        only_self("PhoneLink.__init__()", args, kwargs)?;
        let lock = g(py, "threading")?.getattr("Lock")?.call0()?;
        slf.setattr("_lock", lock)?;
        slf.setattr("_state", "offline")?;
        slf.setattr("udid", py.None())?;
        // "wireless": none on the cable, the app's session over Wi-Fi
        slf.setattr("_link", py.None())?;
        slf.setattr("name", "iPhone")?;
        slf.setattr("reason", "no iPhone or iPad is plugged into this Mac")?;
        slf.setattr("_deadline", 0.0)?;
        slf.setattr("_released", false)?;
        // this link activated the session, so it lets it go
        slf.setattr("_owns", false)?;
        // the connect thread is inside activate(), which holds the session lock
        slf.setattr("_busy", false)?;
        // "iPhone" or "iPad", asked from the phone once it answers
        slf.setattr("_model", "")?;
        // the phone window (a sim_view process)
        slf.setattr("_window", py.None())?;
        // opened on the first delegation, once per request
        slf.setattr("_window_started", false)?;
        // False: no phone window (the app shows the phone in its page)
        slf.setattr("window", true)?;
        // The main agent's provider, model, api_key and speed: an ios_agent
        // child is started with them when the phone comes online (_standby)
        slf.setattr("_standby_for", py.None())?;
        slf.setattr("_standby", py.None())?;
        Ok(())
    }

    #[classmethod]
    #[pyo3(signature = (standby = None), text_signature = "($cls, standby=None)")]
    #[doc = "Look for the phone in the background. Returns at once. standby:\n\
{\"provider\", \"model\", \"api_key\", \"speed\"}, as start() will get them,\n\
to have the child ready when the phone answers."]
    fn start<'py>(cls: &Bound<'py, PyType>, standby: Option<Obj<'py>>) -> PyResult<Obj<'py>> {
        let py = cls.py();
        let link = cls.call0()?;
        link.setattr("_standby_for", standby.unwrap_or_else(|| none(py)))?;
        if g(py, "IS_COMPILED")?.is_truthy()? {
            link.setattr("reason", "ios_agent is unavailable in the packaged app")?;
            return Ok(link);
        }
        // No WebDriverAgent in AutoCua_data: iOS automation is paused for this
        // request. One small terminal line says so, with the command that puts
        // it in place (never downloaded); the slot reads offline with the reason.
        let [missing, wda_message, wda_ready] = imported(py, "AutoCua.utils.wda", ["MISSING", "wda_message", "wda_ready"])?;
        if !wda_ready.call0()?.is_truthy()? {
            link.setattr("reason", &missing)?;
            let print = g(py, "print")?;
            let line = Fmt::new(py).s("\u{1F4F1} ").v(&wda_message.call0()?)?.done()?;
            print.call((line,), Some(&kwargs(py, &[("flush", &boolean(py, true))])?))?;
            return Ok(link);
        }
        let found = (|| -> PyResult<[Obj<'py>; 4]> {
            let [connector] = imported(py, "AutoCua.ios_connector", ["session"])?;
            let [paired_devices, plugged_in_udids] = imported(py, SESSION, ["paired_devices", "plugged_in_udids"])?;
            // newest first
            let paired = paired_devices.call0()?;
            // None: usbmuxd did not answer, so just try
            let plugged = plugged_in_udids.call0()?;
            Ok([connector, paired_devices, paired, plugged])
        })();
        let [connector, paired_devices, mut paired, plugged] = match found {
            Ok(found) => found,
            Err(e) => return except_exception(py, e, |_| Ok(link.clone())),
        };
        if connector.getattr("WIRELESS")?.is_truthy()? {
            // The app's toggle says Wireless: the Wi-Fi only. Xcode starts
            // WebDriverAgent there and activate() picks the phone (the
            // unlocked one first); the cable is left alone.
            if !paired.is_truthy()? {
                link.setattr("reason", "no iPhone or iPad is paired with this Mac")?;
                log(py, || Ok(lit(py, "offline at start: no iPhone is paired")))?;
                return Ok(link);
            }
            link.setattr("_link", "wireless")?;
            // till the connect says more
            link.setattr("reason", "no paired iPhone or iPad answered over the Wi-Fi")?;
        } else {
            // Wired, the default (and every terminal run): the cable only.
            if !plugged.is_none() {
                // paired = [d for d in paired if d.get("udid") in plugged]
                let kept = PyList::empty(py);
                for d in comprehension(&paired)? {
                    let d = d?;
                    if plugged.contains(d.call_method1("get", ("udid",))?)? {
                        kept.append(d)?;
                    }
                }
                paired = kept.into_any();
            }
            if !paired.is_truthy()? {
                // _log("offline at start: no paired phone is plugged in "
                //      f"(paired: {[d.get('name') for d in paired_devices()]}, plugged in: {sorted(plugged or [])})")
                log(py, || {
                    let names = PyList::empty(py);
                    for d in comprehension(&paired_devices.call0()?)? {
                        names.append(d?.call_method1("get", ("name",))?)?;
                    }
                    let line = Fmt::new(py)
                        .s("offline at start: no paired phone is plugged in (paired: ")
                        .v(names.as_any())?
                        .s(", plugged in: ");
                    let sorted = g(py, "sorted")?;
                    let shown = sorted.call1((or(plugged.clone(), || Ok(PyList::empty(py).into_any()))?,))?;
                    line.v(&shown)?.s(")").done()
                })?;
                // nothing paired is plugged in: offline at once
                return Ok(link);
            }
            link.setattr("udid", paired.get_item(0)?.get_item("udid")?)?;
            let name = or(paired.get_item(0)?.call_method1("get", ("name",))?, || Ok(lit(py, "iPhone")))?;
            link.setattr("name", name)?;
        }
        link.setattr("_state", "checking")?;
        link.setattr("_deadline", monotonic(py)?.add(g(py, "CHECK_SEC")?)?)?;
        link.setattr("_give_up", monotonic(py)?.add(g(py, "LATE_SEC")?)?)?;
        link.setattr("_t0", monotonic(py)?)?;
        g(py, "_links")?.call_method1("append", (&link,))?;
        // _log(f"checking {link.name} ({link.udid or 'on Wi-Fi'}), up to {CHECK_SEC}s; this process runs at "
        //      f"{_priority()} priority")
        log(py, || {
            Fmt::new(py)
                .s("checking ")
                .v(&link.getattr("name")?)?
                .s(" (")
                .v(&or(link.getattr("udid")?, || Ok(lit(py, "on Wi-Fi")))?)?
                .s("), up to ")
                .v(&g(py, "CHECK_SEC")?)?
                .s("s; this process runs at ")
                .v(&g(py, "_priority")?.call0()?)?
                .s(" priority")
                .done()
        })?;
        start_thread(&link, "_connect")?;
        Ok(link)
    }

    #[doc = "checking, online or offline. A check past its deadline reads\n\
offline while the connect carries on (it turns online if the phone\n\
answers before LATE_SEC), and so does a phone another AutoCua run took\n\
over (the watch loop cleans that up within WATCH_SEC)."]
    fn state<'py>(slf: &Bound<'py, Self>) -> PyResult<Obj<'py>> {
        let py = slf.py();
        // None from the block: its `return "offline"`.
        let read = locked(slf.as_any(), || -> PyResult<Option<Obj<'py>>> {
            if eq(&slf.getattr("_state")?, "checking")?
                && monotonic(py)?.rich_compare(slf.getattr("_deadline")?, CompareOp::Gt)?.is_truthy()?
            {
                return Ok(None);
            }
            Ok(Some(slf.getattr("_state")?))
        })?;
        let state = match read {
            Some(None) => return Ok(lit(py, "offline")),
            Some(state) => state,
            None => None,
        };
        if eq(local(py, &state, "state")?, "online")? {
            let [wda_session] = imported(py, SESSION, ["wda_session"])?;
            if !wda_session.call_method1("holds", (slf,))?.is_truthy()? {
                return Ok(lit(py, "offline"));
            }
        }
        Ok(local(py, &state, "state")?.clone())
    }

    #[doc = "The connect is still going, also past the check's deadline where\n\
state() reads offline, until the phone answers or LATE_SEC gives up:\n\
ios_agent's slot in <sub_agents> says connecting, not offline."]
    fn connecting<'py>(slf: &Bound<'py, Self>) -> PyResult<Obj<'py>> {
        let py = slf.py();
        // return self._state == "checking" and not self._released
        let answer = locked(slf.as_any(), || -> PyResult<Obj<'py>> {
            let checking = slf.getattr("_state")?.rich_compare("checking", CompareOp::Eq)?;
            if !checking.is_truthy()? {
                return Ok(checking);
            }
            Ok(boolean(py, !slf.getattr("_released")?.is_truthy()?))
        })?;
        Ok(answer.unwrap_or_else(|| none(py)))
    }

    #[doc = "The request is over: close the window and let the phone go. Never\n\
waits on a connect that is still mounting: that thread sees the link\n\
released and lets the phone go itself."]
    fn release(slf: &Bound<'_, Self>) -> PyResult<()> {
        let py = slf.py();
        let mut owns = None;
        let mut win = None;
        let left = locked(slf.as_any(), || -> PyResult<bool> {
            if slf.getattr("_released")?.is_truthy()? {
                return Ok(true);
            }
            slf.setattr("_released", true)?;
            slf.setattr("_state", "offline")?;
            // owns = self._owns and not self._busy
            let mut held = slf.getattr("_owns")?;
            if held.is_truthy()? {
                held = boolean(py, !slf.getattr("_busy")?.is_truthy()?);
            }
            owns = Some(held.clone());
            if held.is_truthy()? {
                slf.setattr("_owns", false)?;
            }
            // win, self._window = self._window, None
            win = Some(slf.getattr("_window")?);
            slf.setattr("_window", py.None())?;
            Ok(false)
        })?;
        if left == Some(true) {
            return Ok(());
        }
        if slf.getattr("udid")?.is_truthy()? {
            log(py, || Fmt::new(py).s("released after ").v(&slf.call_method0("_elapsed")?)?.done())?;
        }
        let close = g(py, "_close_window")?;
        close.call1((local(py, &win, "win")?,))?;
        slf.call_method0("_drop_standby")?;
        if local(py, &owns, "owns")?.is_truthy()? {
            slf.call_method0("_deactivate")?;
        }
        slf.call_method0("_forget")?;
        Ok(())
    }

    // -- the connect thread --
    fn _connect<'py>(slf: &Bound<'py, Self>) -> PyResult<()> {
        let py = slf.py();
        let me = slf.as_any();
        let [wda_session] = imported(py, SESSION, ["wda_session"])?;
        let connected = (|| -> PyResult<()> {
            // A terminal "mobile use" run (a phone or a simulator) may hold the
            // connection from another process; activate() would kill its
            // forward, so never take it.
            let t_busy = monotonic(py)?;
            let busy = wda_session.call_method0("busy_elsewhere")?;
            // _log(f"busy check took {time.monotonic() - t_busy:.1f}s: {'busy' if busy else 'free'}")
            log(py, || {
                let line = Fmt::new(py).s("busy check took ").spec(&monotonic(py)?.sub(&t_busy)?, ".1f")?.s("s: ");
                let word = lit(py, if busy.is_truthy()? { "busy" } else { "free" });
                line.v(&word)?.done()
            })?;
            if busy.is_truthy()? {
                fail(me, || Ok(lit(py, "another AutoCua run is already using the phone connection")))?;
                return Ok(());
            }
            let left = locked(me, || -> PyResult<bool> {
                if slf.getattr("_released")?.is_truthy()? {
                    return Ok(true);
                }
                slf.setattr("_busy", true)?;
                Ok(false)
            })?;
            if left == Some(true) {
                return Ok(());
            }
            let mut res = PyDict::new(py).into_any();
            // lock = getattr(wda_session, "_lock", None)
            let lock = g(py, "getattr")?.call1((&wda_session, "_lock", py.None()))?;
            if !lock.is_none() && lock.call_method0("locked")?.is_truthy()? {
                log(py, || Ok(lit(py, "waiting: the phone session is busy with another caller (its lock is held)")))?;
            }
            // try:
            //     res = wda_session.activate(self.udid, owner=self, link=self._link)
            let activated = (|| -> PyResult<()> {
                let activate = wda_session.getattr("activate")?;
                let udid = slf.getattr("udid")?;
                let link = slf.getattr("_link")?;
                res = activate.call((udid,), Some(&kwargs(py, &[("owner", me), ("link", &link)])?))?;
                Ok(())
            })();
            // finally:
            //     with self._lock:
            //         self._busy = False
            //         self._owns = bool(isinstance(res, dict) and res.get("ok"))
            finally(py, activated, || {
                locked(me, || -> PyResult<()> {
                    slf.setattr("_busy", false)?;
                    let bool_ = g(py, "bool")?;
                    let isinstance = g(py, "isinstance")?;
                    let mut ok = isinstance.call1((&res, g(py, "dict")?))?;
                    if ok.is_truthy()? {
                        ok = res.call_method1("get", ("ok",))?;
                    }
                    slf.setattr("_owns", bool_.call1((ok,))?)?;
                    Ok(())
                })?;
                Ok(())
            })?;
            log(py, || Fmt::new(py).s("activate after ").v(&slf.call_method0("_elapsed")?)?.s(": ").v(&res)?.done())?;
            if !res.call_method1("get", ("ok",))?.is_truthy()? {
                fail(me, || or(g(py, "_reason")?.call1((&res,))?, || Ok(lit(py, "the phone could not be connected"))))?;
                return Ok(());
            }
            if !slf.getattr("udid")?.is_truthy()? {
                // Over Wi-Fi activate() picked the phone: its name for the label
                let [paired_devices] = imported(py, SESSION, ["paired_devices"])?;
                slf.setattr("udid", res.call_method1("get", ("udid",))?)?;
                // self.name = next((d.get("name") for d in paired_devices() if d.get("udid") == self.udid),
                //                  None) or self.name
                let next = g(py, "next")?;
                let names = Genexpr::made(&paired_devices.call0()?, Body::Named { link: me.clone().unbind() })?;
                let name = or(next.call1((names, py.None()))?, || slf.getattr("name"))?;
                slf.setattr("name", name)?;
            }
            let mut last = none(py);
            let mut past_check = false;
            let mut released = None;
            let mut give_up = None;
            let mut late = None;
            loop {
                locked(me, || -> PyResult<()> {
                    released = Some(slf.getattr("_released")?);
                    let clock = monotonic(py)?;
                    give_up = Some(clock.rich_compare(slf.getattr("_give_up")?, CompareOp::Gt)?);
                    late = Some(clock.rich_compare(slf.getattr("_deadline")?, CompareOp::Gt)?);
                    Ok(())
                })?;
                if local(py, &released, "released")?.is_truthy()? {
                    // lets the phone go if this link owns it
                    fail(me, || Ok(lit(py, "the request ended")))?;
                    return Ok(());
                }
                if local(py, &give_up, "give_up")?.is_truthy()? {
                    fail(me, || {
                        Fmt::new(py).s("the phone did not answer within ").v(&g(py, "LATE_SEC")?)?.s(" seconds").done()
                    })?;
                    return Ok(());
                }
                if local(py, &late, "late")?.is_truthy()? && !past_check {
                    past_check = true;
                    log(py, || {
                        Fmt::new(py)
                            .s("past the ")
                            .v(&g(py, "CHECK_SEC")?)?
                            .s("s check, still connecting: ios_agent reads connecting until the phone answers (up to ")
                            .v(&g(py, "LATE_SEC")?)?
                            .s("s)")
                            .done()
                    })?;
                }
                let st = wda_session.call_method0("status")?;
                if ne(&st.call_method1("get", ("state",))?, &last)? {
                    last = st.call_method1("get", ("state",))?;
                    log(py, || Fmt::new(py).s("status after ").v(&slf.call_method0("_elapsed")?)?.s(": ").v(&st)?.done())?;
                }
                if eq(&st.call_method1("get", ("state",))?, "connected")? {
                    break;
                }
                // if st.get("state") in ("error", "disconnected"):
                if PyTuple::new(py, ["error", "disconnected"])?.contains(st.call_method1("get", ("state",))?)? {
                    fail(me, || or(g(py, "_reason")?.call1((&st,))?, || Ok(lit(py, "the phone could not be connected"))))?;
                    return Ok(());
                }
                sleep(py, || int(py, 1))?;
            }
            // What the phone is, for the window's label and frame: asked once
            // now, while nothing else is talking to it yet. The paired name is
            // whatever the person called the phone: add what it is.
            slf.setattr("_model", g(py, "_device_model")?.call0()?)?;
            if slf.getattr("_model")?.is_truthy()? {
                let model = slf.getattr("_model")?.call_method0("lower")?;
                if !slf.getattr("name")?.call_method0("lower")?.contains(model)? {
                    // self.name = f"{self.name} · {self._model}"
                    let named =
                        Fmt::new(py).v(&slf.getattr("name")?)?.s(" \u{B7} ").v(&slf.getattr("_model")?)?.done()?;
                    slf.setattr("name", named)?;
                }
            }
            locked(me, || -> PyResult<()> {
                let gone = slf.getattr("_released")?;
                released = Some(gone.clone());
                if !gone.is_truthy()? {
                    slf.setattr("_state", "online")?;
                }
                Ok(())
            })?;
            if local(py, &released, "released")?.is_truthy()? {
                fail(me, || Ok(lit(py, "the request ended")))?;
                return Ok(());
            }
            // _log(f"online after {self._elapsed()}: {self.name}"
            //      + (" (sharing the app's Mobile use session)" if res.get("shared") else "")
            //      + (" (kept warm from the last request)" if res.get("warm") else "")
            //      + (f" (after the {CHECK_SEC}s check)" if past_check else ""))
            log(py, || {
                let line = Fmt::new(py)
                    .s("online after ")
                    .v(&slf.call_method0("_elapsed")?)?
                    .s(": ")
                    .v(&slf.getattr("name")?)?
                    .done()?;
                let shared = res.call_method1("get", ("shared",))?.is_truthy()?;
                let line = line.add(if shared { " (sharing the app's Mobile use session)" } else { "" })?;
                let warm = res.call_method1("get", ("warm",))?.is_truthy()?;
                let line = line.add(if warm { " (kept warm from the last request)" } else { "" })?;
                let after = if past_check {
                    Fmt::new(py).s(" (after the ").v(&g(py, "CHECK_SEC")?)?.s("s check)").done()?
                } else {
                    lit(py, "")
                };
                line.add(after)
            })?;
            slf.call_method0("_start_standby")?;
            slf.call_method0("_watch")?;
            Ok(())
        })();
        match connected {
            Ok(()) => Ok(()),
            Err(e) => except_exception(py, e, |e| {
                fail(me, || Fmt::new(py).s("the phone check failed: ").v(e.value(py))?.done())
            }),
        }
    }

    fn _elapsed<'py>(slf: &Bound<'py, Self>) -> PyResult<Obj<'py>> {
        let py = slf.py();
        // f"{time.monotonic() - getattr(self, '_t0', time.monotonic()):.1f}s"
        let clock = monotonic(py)?;
        let getattr = g(py, "getattr")?;
        let t0 = getattr.call1((slf, "_t0", monotonic(py)?))?;
        Fmt::new(py).spec(&clock.sub(t0)?, ".1f")?.s("s").done()
    }

    #[doc = "Open the phone window, when a task is first delegated to the phone.\n\
Returns at once; the window comes up on its own thread. Once per\n\
request: later delegations find it open, and it closes when the\n\
request lets the phone go."]
    fn show_window(slf: &Bound<'_, Self>) -> PyResult<()> {
        let left = locked(slf.as_any(), || -> PyResult<bool> {
            if !slf.getattr("window")?.is_truthy()?
                || slf.getattr("_released")?.is_truthy()?
                || ne(&slf.getattr("_state")?, "online")?
                || slf.getattr("_window_started")?.is_truthy()?
            {
                return Ok(true);
            }
            slf.setattr("_window_started", true)?;
            Ok(false)
        })?;
        if left == Some(true) {
            return Ok(());
        }
        start_thread(slf.as_any(), "_open_window")
    }

    #[doc = "\"iPhone connected\" shimmering on the gradient, then the live screen."]
    fn _open_window(slf: &Bound<'_, Self>) -> PyResult<()> {
        let py = slf.py();
        let me = slf.as_any();
        let [sim_view] = imported(py, "AutoCua.utils", ["sim_view"])?;
        let [wda_session] = imported(py, SESSION, ["wda_session"])?;
        // win = sim_view.open_view(text=f"{self._model or 'Phone'} connected", title=self.name,
        //                          device="ipad" if self._model.lower() == "ipad" else "iphone")
        let open_view = sim_view.getattr("open_view")?;
        let text = Fmt::new(py).v(&or(slf.getattr("_model")?, || Ok(lit(py, "Phone")))?)?.s(" connected").done()?;
        let title = slf.getattr("name")?;
        let ipad = eq(&slf.getattr("_model")?.call_method0("lower")?, "ipad")?;
        let device = lit(py, if ipad { "ipad" } else { "iphone" });
        let mut win = open_view.call((), Some(&kwargs(py, &[("text", &text), ("title", &title), ("device", &device)])?))?;
        let opened = monotonic(py)?;
        let mut keep = None;
        locked(me, || -> PyResult<()> {
            // keep = not self._released and self._state == "online"
            let kept = if slf.getattr("_released")?.is_truthy()? {
                boolean(py, false)
            } else {
                slf.getattr("_state")?.rich_compare("online", CompareOp::Eq)?
            };
            keep = Some(kept.clone());
            if kept.is_truthy()? {
                slf.setattr("_window", &win)?;
            }
            Ok(())
        })?;
        if !local(py, &keep, "keep")?.is_truthy()? {
            g(py, "_close_window")?.call1((&win,))?;
            return Ok(());
        }
        let port = wda_session.call_method0("screen_stream")?;
        if !port.is_truthy()? {
            locked(me, || -> PyResult<()> {
                // win, self._window = self._window, None
                win = slf.getattr("_window")?;
                slf.setattr("_window", py.None())?;
                Ok(())
            })?;
            g(py, "_close_window")?.call1((&win,))?;
            return Ok(());
        }
        // _stream_up(port, timeout=10)
        g(py, "_stream_up")?.call((&port,), Some(&kwargs(py, &[("timeout", &int(py, 10)?)])?))?;
        // Let the shimmering words be seen before the phone takes their place.
        // rest = SHIMMER_SEC - (time.monotonic() - opened)
        let shimmer = g(py, "SHIMMER_SEC")?;
        let rest = shimmer.sub(monotonic(py)?.sub(&opened)?)?;
        if rest.rich_compare(0, CompareOp::Gt)?.is_truthy()? {
            sleep(py, || Ok(rest.clone()))?;
        }
        let left = locked(me, || -> PyResult<bool> {
            Ok(slf.getattr("_released")?.is_truthy()? || !slf.getattr("_window")?.is(&win))
        })?;
        if left == Some(true) {
            return Ok(());
        }
        // sim_view.show_phones(win, [{"name": self.name, "port": port}])
        let show_phones = sim_view.getattr("show_phones")?;
        let phone = controller::dict(py, &[("name", &slf.getattr("name")?), ("port", &port)])?;
        show_phones.call1((&win, PyList::new(py, [phone])?))?;
        Ok(())
    }

    #[doc = "Keep the phone's state true: a pulled cable (or New chat in the app)\n\
ends the session, and ios_agent goes offline."]
    fn _watch(slf: &Bound<'_, Self>) -> PyResult<()> {
        let py = slf.py();
        let me = slf.as_any();
        let [wda_session, plugged_in_udids] = imported(py, SESSION, ["wda_session", "plugged_in_udids"])?;
        loop {
            sleep(py, || g(py, "WATCH_SEC"))?;
            let left = locked(me, || -> PyResult<bool> {
                if slf.getattr("_released")?.is_truthy()? {
                    return Ok(true);
                }
                ne(&slf.getattr("_state")?, "online")
            })?;
            if left == Some(true) {
                return Ok(());
            }
            // Another AutoCua run (a terminal "mobile use" run) took the phone:
            // its activate() killed this link's forward. WDA still answers on
            // the port, but for that run, so status() alone cannot tell.
            if !wda_session.call_method1("holds", (slf,))?.is_truthy()? {
                // A session that died says so in status() (the re-plug watchdog
                // gave up, a runner that could not start); a take-over does
                // not: WDA still answers there, for the other run.
                let st = match wda_session.call_method0("status") {
                    Ok(st) => st,
                    Err(e) => except_exception(py, e, |_| Ok(PyDict::new(py).into_any()))?,
                };
                fail(me, || {
                    if eq(&st.call_method1("get", ("state",))?, "error")? {
                        g(py, "_reason")?.call1((&st,))
                    } else {
                        Ok(lit(py, "another AutoCua run took over the phone"))
                    }
                })?;
                return Ok(());
            }
            let st = match wda_session.call_method0("status") {
                Ok(st) => st,
                Err(e) => {
                    except_exception(py, e, |_| Ok(()))?;
                    continue;
                }
            };
            if eq(&st.call_method1("get", ("state",))?, "connected")? {
                continue;
            }
            // if st.get("state") in ("error", "disconnected"):
            if PyTuple::new(py, ["error", "disconnected"])?.contains(st.call_method1("get", ("state",))?)? {
                fail(me, || or(g(py, "_reason")?.call1((&st,))?, || Ok(lit(py, "the phone disconnected"))))?;
                return Ok(());
            }
            // "connecting": WDA did not answer in time. It answers /status on
            // the same queue as the agent's own requests, and a dense screen
            // can keep it busy for a while, so a slow answer means nothing on
            // its own. Off the cable is what counts (over Wi-Fi status() says
            // when Xcode's run ended).
            if eq(&slf.getattr("_link")?, "wireless")? {
                continue;
            }
            let plugged = plugged_in_udids.call0()?;
            if !plugged.is_none() && !plugged.contains(slf.getattr("udid")?)? {
                // A re-plug (QuickTime's screen mirror picking the phone) takes
                // it off the cable for well under a second and the session
                // starts itself again (session.py's watchdog): look once more
                // before calling it unplugged.
                sleep(py, || int(py, 3))?;
                let plugged = plugged_in_udids.call0()?;
                if !plugged.is_none() && !plugged.contains(slf.getattr("udid")?)? {
                    fail(me, || Ok(lit(py, "the phone was unplugged")))?;
                    return Ok(());
                }
            }
        }
    }

    fn _fail<'py>(slf: &Bound<'py, Self>, reason: Obj<'py>) -> PyResult<()> {
        let py = slf.py();
        let mut owns = None;
        let mut win = None;
        locked(slf.as_any(), || -> PyResult<()> {
            slf.setattr("_state", "offline")?;
            if !slf.getattr("_released")?.is_truthy()? {
                let kept = or(reason.clone(), || slf.getattr("reason"))?;
                slf.setattr("reason", kept)?;
            }
            // owns, self._owns = self._owns, False
            owns = Some(slf.getattr("_owns")?);
            slf.setattr("_owns", false)?;
            // win, self._window = self._window, None
            win = Some(slf.getattr("_window")?);
            slf.setattr("_window", py.None())?;
            Ok(())
        })?;
        log(py, || Fmt::new(py).s("offline after ").v(&slf.call_method0("_elapsed")?)?.s(": ").v(&reason)?.done())?;
        if local(py, &owns, "owns")?.is_truthy()? {
            // The session's own log (pymobiledevice3's words) says where the
            // start stalled; deactivate() deletes it, so read it first.
            let read = (|| -> PyResult<Obj<'py>> {
                let [wda_session] = imported(py, SESSION, ["wda_session"])?;
                wda_session.call_method0("_log_tail")
            })();
            let tail = match read {
                Ok(tail) => tail,
                Err(e) => except_exception(py, e, |_| Ok(lit(py, "")))?,
            };
            if tail.is_truthy()? {
                // _log("session log tail:\n    " + "\n    ".join(tail.splitlines()[-12:]))
                log(py, || {
                    let join = lit(py, "\n    ").getattr("join")?;
                    let last = slice(&tail.call_method0("splitlines")?, Some(&int(py, -12)?), None)?;
                    lit(py, "session log tail:\n    ").add(join.call1((last,))?)
                })?;
            }
        }
        let close = g(py, "_close_window")?;
        close.call1((local(py, &win, "win")?,))?;
        slf.call_method0("_drop_standby")?;
        if local(py, &owns, "owns")?.is_truthy()? {
            slf.call_method0("_deactivate")?;
        }
        slf.call_method0("_forget")?;
        Ok(())
    }

    // -- the standby child --
    #[doc = "Start the request's ios_agent child now, built and waiting for\n\
its task (ios_agent_child.py --standby): when the main agent sends one,\n\
nothing loads first (a busy Mac took minutes to). Built with the main\n\
agent's provider and model, which start() then gets."]
    fn _start_standby<'py>(slf: &Bound<'py, Self>) -> PyResult<()> {
        let py = slf.py();
        let args = slf.getattr("_standby_for")?;
        if !args.is_truthy()? || !slf.getattr("udid")?.is_truthy()? {
            return Ok(());
        }
        let mut key = Vec::with_capacity(4);
        for field in ["provider", "model", "api_key", "speed"] {
            key.push(args.call_method1("get", (field,))?);
        }
        let key = PyTuple::new(py, key)?;
        // child = _spawn(self.udid, *key)
        let spawned = (|| -> PyResult<Obj<'py>> {
            let spawn = g(py, "_spawn")?;
            let mut given = vec![slf.getattr("udid")?];
            given.extend(key.iter());
            spawn.call1(PyTuple::new(py, given)?)
        })();
        let child = match spawned {
            Ok(child) => child,
            Err(e) => {
                return except_exception(py, e, |e| {
                    log(py, || Fmt::new(py).s("no ios_agent started ahead: ").v(e.value(py))?.done())
                });
            }
        };
        child.set_item("key", &key)?;
        let pid = child.get_item("proc")?.getattr("pid")?;
        let mut child = Some(child);
        locked(slf.as_any(), || -> PyResult<()> {
            if !slf.getattr("_released")?.is_truthy()? && eq(&slf.getattr("_state")?, "online")? {
                // self._standby, child = child, None
                if let Some(kept) = child.as_ref() {
                    slf.setattr("_standby", kept)?;
                }
                child = None;
            }
            Ok(())
        })?;
        match child {
            Some(child) => {
                // the request ended meanwhile
                g(py, "_end_standby")?.call1((child,))?;
            }
            None => {
                log(py, || {
                    Fmt::new(py).s("ios_agent started ahead, waiting for its task (pid ").v(&pid)?.s(")").done()
                })?;
            }
        }
        Ok(())
    }

    #[doc = "The standby child when it was built the way start() asks and still\n\
runs: it is that run's now. None otherwise, and start() starts one."]
    fn take_standby<'py>(
        slf: &Bound<'py, Self>,
        provider: Obj<'py>,
        model: Obj<'py>,
        api_key: Obj<'py>,
        speed: Obj<'py>,
    ) -> PyResult<Obj<'py>> {
        let py = slf.py();
        let child = take_child(slf.as_any())?;
        if child.is_none() {
            return Ok(none(py));
        }
        let key = child.get_item("key")?;
        let wanted = PyTuple::new(py, [provider, model, api_key, speed])?;
        if eq(&key, wanted)? && child.get_item("proc")?.call_method0("poll")?.is_none() {
            return Ok(child);
        }
        g(py, "_end_standby")?.call1((&child,))?;
        Ok(none(py))
    }

    fn _drop_standby(slf: &Bound<'_, Self>) -> PyResult<()> {
        let py = slf.py();
        let child = take_child(slf.as_any())?;
        if !child.is_none() {
            g(py, "_end_standby")?.call1((child,))?;
        }
        Ok(())
    }

    #[doc = "Let the phone go (session.py keeps a live session warm for the next\n\
request), unless a later request took the session over."]
    fn _deactivate(slf: &Bound<'_, Self>) -> PyResult<()> {
        let py = slf.py();
        let let_go = (|| -> PyResult<()> {
            let [wda_session] = imported(py, SESSION, ["wda_session"])?;
            let deactivate = wda_session.getattr("deactivate")?;
            deactivate.call((), Some(&kwargs(py, &[("owner", slf.as_any())])?))?;
            Ok(())
        })();
        match let_go {
            Ok(()) => Ok(()),
            Err(e) => except_exception(py, e, |_| Ok(())),
        }
    }

    fn _forget(slf: &Bound<'_, Self>) -> PyResult<()> {
        let py = slf.py();
        let removed = (|| -> PyResult<()> {
            g(py, "_links")?.call_method1("remove", (slf,))?;
            Ok(())
        })();
        match removed {
            Ok(()) => Ok(()),
            Err(e) => except_kinds(py, e, || g(py, "ValueError"), |_| Ok(())),
        }
    }
}

// ---------------------------------------------------------------- the runs --

#[pyfunction]
#[pyo3(name = "_milestone_notes")]
#[doc = "What the iOS agent wrote to its scratchpad during this run: the salvage\n\
when the `done` value is thin or the run never reached `done`."]
fn milestone_notes<'py>(py: Python<'py>, run: Obj<'py>) -> PyResult<Obj<'py>> {
    let p = g(py, "_IOS_SCRATCHPAD")?.div("milestone")?.div("milestone.md")?;
    let read = (|| -> PyResult<Option<Obj<'py>>> {
        if p.call_method0("exists")?.is_truthy()? {
            let mtime = p.call_method0("stat")?.getattr("st_mtime")?;
            if mtime.rich_compare(run.get_item("started")?, CompareOp::Ge)?.is_truthy()? {
                let text = p.call_method("read_text", (), Some(&kwargs(py, &[("encoding", &lit(py, "utf-8"))])?))?;
                return Ok(Some(text.call_method0("strip")?));
            }
        }
        Ok(None)
    })();
    match read {
        Ok(Some(text)) => return Ok(text),
        Ok(None) => {}
        Err(e) => except_kinds(py, e, || g(py, "OSError"), |_| Ok(()))?,
    }
    Ok(lit(py, ""))
}

#[pyfunction]
#[pyo3(name = "_tail", signature = (path, lines = Given::Missing), text_signature = "(path, lines=30)")]
fn tail<'py>(py: Python<'py>, path: Obj<'py>, lines: Given<'py>) -> PyResult<Obj<'py>> {
    let lines = match lines {
        Given::Value(lines) => lines,
        Given::Missing => int(py, 30)?,
    };
    let read = (|| -> PyResult<Obj<'py>> {
        // "\n".join(path.read_text(encoding="utf-8", errors="replace").splitlines()[-lines:])
        let join = lit(py, "\n").getattr("join")?;
        let options = kwargs(py, &[("encoding", &lit(py, "utf-8")), ("errors", &lit(py, "replace"))])?;
        let all = path.call_method("read_text", (), Some(&options))?.call_method0("splitlines")?;
        let last = slice(&all, Some(&lines.neg()?), None)?;
        join.call1((last,))
    })();
    match read {
        Ok(text) => Ok(text),
        Err(e) => except_kinds(py, e, || g(py, "OSError"), |_| Ok(lit(py, ""))),
    }
}

#[pyfunction]
#[pyo3(name = "start", signature = (task, provider, model, api_key = None, speed = None, phone = None))]
#[doc = "Start one ios_agent on `task` on the request's connected phone and\n\
return its run record, the dict `outcome` and `stop` take. Raises\n\
IOSAgentError when it cannot start."]
fn start_run<'py>(
    py: Python<'py>,
    task: Obj<'py>,
    provider: Obj<'py>,
    model: Obj<'py>,
    api_key: Option<Obj<'py>>,
    speed: Option<Obj<'py>>,
    phone: Option<Obj<'py>>,
) -> PyResult<Obj<'py>> {
    let api_key = api_key.unwrap_or_else(|| none(py));
    let speed = speed.unwrap_or_else(|| none(py));
    if g(py, "IS_COMPILED")?.is_truthy()? {
        return Err(throw(py, "IOSAgentError", || Ok(lit(py, "ios_agent is unavailable in the packaged app"))));
    }
    let phone = match phone {
        Some(phone) if !phone.is_none() && !ne(&phone.call_method0("state")?, "online")? => phone,
        _ => return Err(throw(py, "IOSAgentError", || Ok(lit(py, "ios_agent is currently offline")))),
    };
    // One phone, one agent: a second one would tap over the first.
    let any = g(py, "any")?;
    if any.call1((Genexpr::made(&g(py, "_runs")?, Body::Working)?,))?.is_truthy()? {
        return Err(throw(py, "IOSAgentError", || {
            Ok(lit(
                py,
                "an ios_agent is still at work and only one runs at a time: \
                 hold for it with agent_wait, then start the next",
            ))
        }));
    }

    let format = g(py, "_TASK_TEMPLATE")?.getattr("format")?;
    let text = format.call((), Some(&kwargs(py, &[("task", &task)])?))?;
    // The child the link started when the phone came online, built and
    // waiting: it gets the task as one line and begins at once.
    let take = phone.getattr("take_standby")?;
    let mut child = take.call1((&provider, &model, &api_key, &speed))?;
    if !child.is_none() {
        let sent = (|| -> PyResult<()> {
            let write = child.get_item("proc")?.getattr("stdin")?.getattr("write")?;
            let dumps = g(py, "json")?.getattr("dumps")?;
            let line = dumps.call1((controller::dict(py, &[("task", &text)])?,))?.add("\n")?;
            write.call1((line.call_method1("encode", ("utf-8",))?,))?;
            child.get_item("proc")?.getattr("stdin")?.call_method0("close")?;
            Ok(())
        })();
        if let Err(e) = sent {
            except_kinds(py, e, || pair_of(py, "OSError", "ValueError"), |_| {
                g(py, "_end_standby")?.call1((&child,))?;
                Ok(())
            })?;
            child = none(py);
        }
    }
    if child.is_none() {
        let spawned = (|| -> PyResult<Obj<'py>> {
            let spawn = g(py, "_spawn")?;
            let udid = phone.getattr("udid")?;
            spawn.call((udid, &provider, &model, &api_key, &speed), Some(&kwargs(py, &[("task", &text)])?))
        })();
        child = match spawned {
            Ok(child) => child,
            Err(e) => {
                return except_exception(py, e, |e| {
                    Err(throw(py, "IOSAgentError", || {
                        Fmt::new(py).s("ios_agent could not be started: ").v(e.value(py))?.done()
                    }))
                });
            }
        };
    }

    let run_dir = child.get_item("run_dir")?;
    let session_id = child.get_item("session_id")?;
    let subprocess = child.get_item("proc")?;
    let result_file = run_dir.div("result.json")?;
    let log_file = run_dir.div("agent.log")?;
    let started = g(py, "time")?.getattr("time")?.call0()?;
    let deadline = monotonic(py)?.add(g(py, "TIMEOUT_SEC")?)?;
    let run = controller::dict(
        py,
        &[
            ("session_id", &session_id),
            ("subprocess", &subprocess),
            ("result_file", &result_file),
            ("log_file", &log_file),
            ("started", &started),
            ("deadline", &deadline),
            ("stopped", &boolean(py, false)),
        ],
    )?
    .into_any();
    g(py, "_runs")?.call_method1("append", (&run,))?;
    // threading.Thread(target=_mind_start, args=(run, child["cmd"] + ["--task", text], child["env"], run_dir),
    //                  daemon=True).start()
    let thread = g(py, "threading")?.getattr("Thread")?;
    let target = g(py, "_mind_start")?;
    let again = child.get_item("cmd")?.add(PyList::new(py, [lit(py, "--task"), text.clone()])?)?;
    let env = child.get_item("env")?;
    let args = PyTuple::new(py, [&run, &again, &env, &run_dir])?.into_any();
    let options = kwargs(py, &[("target", &target), ("args", &args), ("daemon", &boolean(py, true))])?;
    thread.call((), Some(&options))?.call_method0("start")?;
    // The phone has work now: show it (the first time in this request)
    phone.call_method0("show_window")?;
    Ok(run)
}

#[pyfunction]
#[pyo3(name = "_spawn", signature = (udid, provider, model, api_key = None, speed = None, task = None))]
#[doc = "One child in a new run folder: on `task`, or, with no task, a standby\n\
that gets ready and reads its task from stdin. Returns {\"session_id\",\n\
\"run_dir\", \"proc\", \"cmd\", \"env\"}; cmd + [\"--task\", text] starts it again."]
fn spawn<'py>(
    py: Python<'py>,
    udid: Obj<'py>,
    provider: Obj<'py>,
    model: Obj<'py>,
    api_key: Option<Obj<'py>>,
    speed: Option<Obj<'py>>,
    task: Option<Obj<'py>>,
) -> PyResult<Obj<'py>> {
    let api_key = api_key.unwrap_or_else(|| none(py));
    let speed = speed.unwrap_or_else(|| none(py));
    let task = task.unwrap_or_else(|| none(py));
    let [wda_port] = imported(py, SESSION, ["WDA_PORT"])?;

    // sid = f"ios_{int(time.time())}_{uuid.uuid4().hex[:6]}"
    let int_ = g(py, "int")?;
    let seconds = int_.call1((g(py, "time")?.getattr("time")?.call0()?,))?;
    let sid = Fmt::new(py).s("ios_").v(&seconds)?.s("_");
    let hex = g(py, "uuid")?.getattr("uuid4")?.call0()?.getattr("hex")?;
    let sid = sid.v(&slice(&hex, None, Some(&int(py, 6)?))?)?.done()?;
    let run_dir = g(py, "data_root")?.call0()?.div("ios_agent")?.div(&sid)?;
    let yes = boolean(py, true);
    let mkdir = run_dir.getattr("mkdir")?;
    mkdir.call((), Some(&kwargs(py, &[("parents", &yes), ("exist_ok", &yes)])?))?;

    let executable = g(py, "sys")?.getattr("executable")?;
    let str_ = g(py, "str")?;
    let child = str_.call1((g(py, "_CHILD")?,))?;
    let str_ = g(py, "str")?;
    let result = str_.call1((run_dir.div("result.json")?,))?;
    let mut cmd = PyList::new(
        py,
        [
            executable,
            child,
            lit(py, "--provider"),
            provider.clone(),
            lit(py, "--model"),
            model,
            lit(py, "--result"),
            result,
        ],
    )?
    .into_any();
    if speed.is_truthy()? {
        let str_ = g(py, "str")?;
        let more = PyList::new(py, [lit(py, "--speed"), str_.call1((&speed,))?])?;
        cmd = add_in_place(&cmd, more.as_any())?;
    }
    let env = g(py, "os")?.getattr("environ")?.call_method0("copy")?;
    env.set_item("PYTHONUNBUFFERED", "1")?;
    // The child's cwd is outside the repo, so make the package importable.
    let str_ = g(py, "str")?;
    let root = str_.call1((g(py, "_REPO_ROOT")?,))?;
    let path = root
        .add(g(py, "os")?.getattr("pathsep")?)?
        .add(env.call_method1("get", ("PYTHONPATH", ""))?)?;
    env.set_item("PYTHONPATH", path)?;
    // The phone this process connected: WDA on the cable forward's port (the
    // iOS package reads it at import, so it is set before the child starts),
    // and pymobiledevice3 pointed at this phone for the app list.
    let str_ = g(py, "str")?;
    env.set_item("AutoCua_WDA_PORT", str_.call1((&wda_port,))?)?;
    env.set_item("PYMOBILEDEVICE3_UDID", &udid)?;
    // parallel-simulator scoping, never for the phone
    env.call_method1("pop", ("AutoCua_IOS_SESSION", py.None()))?;
    if api_key.is_truthy()? && g(py, "_PROVIDER_ENV_KEY")?.contains(&provider)? {
        let name = g(py, "_PROVIDER_ENV_KEY")?.get_item(&provider)?;
        env.set_item(name, &api_key)?;
    }

    // stdout/stderr go to a file: the iOS agent prints a lot, and a PIPE
    // nobody drains would deadlock it.
    let open = g(py, "open")?;
    let file = open.call1((run_dir.div("agent.log")?, "ab"))?;
    let proc = with(&file, |log| -> PyResult<Obj<'py>> {
        let popen = g(py, "subprocess")?.getattr("Popen")?;
        // cmd + (["--task", task] if task is not None else ["--standby"])
        let more = if !task.is_none() {
            PyList::new(py, [lit(py, "--task"), task.clone()])?
        } else {
            PyList::new(py, [lit(py, "--standby")])?
        };
        let line = cmd.add(more)?;
        let str_ = g(py, "str")?;
        let cwd = str_.call1((&run_dir,))?;
        let stdin = if !task.is_none() {
            g(py, "subprocess")?.getattr("DEVNULL")?
        } else {
            g(py, "subprocess")?.getattr("PIPE")?
        };
        let stderr = g(py, "subprocess")?.getattr("STDOUT")?;
        let options = kwargs(
            py,
            &[("cwd", &cwd), ("env", &env), ("stdin", &stdin), ("stdout", log), ("stderr", &stderr)],
        )?;
        popen.call((line,), Some(&options))
    })?;
    let proc = local(py, &proc, "proc")?;
    let made = [("session_id", &sid), ("run_dir", &run_dir), ("proc", proc), ("cmd", &cmd), ("env", &env)];
    Ok(controller::dict(py, &made)?.into_any())
}

#[pyfunction]
#[pyo3(name = "_end_standby")]
#[doc = "A standby that got no task: it goes, and its run folder with it."]
fn end_standby<'py>(py: Python<'py>, child: Obj<'py>) -> PyResult<()> {
    let ended = (|| -> PyResult<()> {
        child.get_item("proc")?.call_method0("kill")?;
        let wait = child.get_item("proc")?.getattr("wait")?;
        wait.call((), Some(&kwargs(py, &[("timeout", &int(py, 5)?)])?))?;
        Ok(())
    })();
    if let Err(e) = ended {
        except_exception(py, e, |_| Ok(()))?;
    }
    let rmtree = g(py, "shutil")?.getattr("rmtree")?;
    rmtree.call((child.get_item("run_dir")?,), Some(&kwargs(py, &[("ignore_errors", &boolean(py, true))])?))?;
    Ok(())
}

/// `run["stopped"] or <proc>.poll() is not None or events.exists()`: the run
/// has no need of a second start.
fn begun<'py>(run: &Obj<'py>, proc: impl FnOnce() -> PyResult<Obj<'py>>, events: &Obj<'py>) -> PyResult<bool> {
    Ok(run.get_item("stopped")?.is_truthy()?
        || !proc()?.call_method0("poll")?.is_none()
        || events.call_method0("exists")?.is_truthy()?)
}

#[pyfunction]
#[pyo3(name = "_mind_start")]
#[doc = "Start the child again, once, when it has not begun its run within\n\
START_SEC. Its log so far is kept as agent_stuck.log: the child writes\n\
there where it was waiting (ios_agent_child.py)."]
fn mind_start<'py>(py: Python<'py>, run: Obj<'py>, cmd: Obj<'py>, env: Obj<'py>, run_dir: Obj<'py>) -> PyResult<()> {
    let events = run_dir.div("events.jsonl")?;
    let deadline = monotonic(py)?.add(g(py, "START_SEC")?)?;
    while monotonic(py)?.rich_compare(&deadline, CompareOp::Lt)?.is_truthy()? {
        if begun(&run, || run.get_item("subprocess"), &events)? {
            return Ok(());
        }
        sleep(py, || Ok(0.5f64.into_pyobject(py)?.into_any()))?;
    }
    let old = run.get_item("subprocess")?;
    if begun(&run, || Ok(old.clone()), &events)? {
        return Ok(());
    }
    log(py, || {
        Fmt::new(py)
            .v(&run.get_item("session_id")?)?
            .s(" did not begin within ")
            .v(&g(py, "START_SEC")?)?
            .s("s: starting it again")
            .done()
    })?;
    // outcome() waits meanwhile
    run.set_item("restarting", true)?;
    let again = (|| -> PyResult<()> {
        let ended = (|| -> PyResult<()> {
            old.call_method0("kill")?;
            old.call_method("wait", (), Some(&kwargs(py, &[("timeout", &int(py, 5)?)])?))?;
            Ok(())
        })();
        if let Err(e) = ended {
            except_exception(py, e, |_| Ok(()))?;
        }
        let renamed = (|| -> PyResult<()> {
            let rename = run.get_item("log_file")?.getattr("rename")?;
            rename.call1((run_dir.div("agent_stuck.log")?,))?;
            Ok(())
        })();
        if let Err(e) = renamed {
            except_kinds(py, e, || g(py, "OSError"), |_| Ok(()))?;
        }
        let started = (|| -> PyResult<()> {
            // with open(run["log_file"], "ab") as log:
            let open = g(py, "open")?;
            let file = open.call1((run.get_item("log_file")?, "ab"))?;
            with(&file, |log| -> PyResult<()> {
                let popen = g(py, "subprocess")?.getattr("Popen")?;
                let str_ = g(py, "str")?;
                let cwd = str_.call1((&run_dir,))?;
                let stdin = g(py, "subprocess")?.getattr("DEVNULL")?;
                let stderr = g(py, "subprocess")?.getattr("STDOUT")?;
                let options = kwargs(
                    py,
                    &[("cwd", &cwd), ("env", &env), ("stdin", &stdin), ("stdout", log), ("stderr", &stderr)],
                )?;
                run.set_item("subprocess", popen.call((&cmd,), Some(&options))?)
            })?;
            Ok(())
        })();
        if let Err(e) = started {
            return except_exception(py, e, |e| {
                log(py, || {
                    Fmt::new(py)
                        .v(&run.get_item("session_id")?)?
                        .s(" could not be started again: ")
                        .v(e.value(py))?
                        .done()
                })
            });
        }
        // stopped meanwhile, while stop() saw the old one
        if run.get_item("stopped")?.is_truthy()? {
            g(py, "stop")?.call1((&run,))?;
        }
        Ok(())
    })();
    finally(py, again, || run.set_item("restarting", false))
}

#[pyfunction]
#[doc = "End a run from outside (Stop, the end of the main agent's request, or\n\
the phone going away). The phone session stays: it belongs to the link."]
fn stop<'py>(py: Python<'py>, run: Obj<'py>) -> PyResult<()> {
    run.set_item("stopped", true)?;
    let proc = run.call_method1("get", ("subprocess",))?;
    if proc.is_none() || !proc.call_method0("poll")?.is_none() {
        return Ok(());
    }
    let ended = (|| -> PyResult<()> {
        proc.call_method0("terminate")?;
        proc.call_method("wait", (), Some(&kwargs(py, &[("timeout", &int(py, 5)?)])?))?;
        Ok(())
    })();
    let Err(e) = ended else {
        return Ok(());
    };
    let _handling = Handling::new(py, &e);
    let timeout = (|| g(py, "subprocess")?.getattr("TimeoutExpired"))().map_err(|raised| now(py, raised))?;
    if caught(py, &e, &timeout)? {
        proc.call_method0("kill").map_err(|raised| now(py, raised))?;
        proc.call_method0("wait").map_err(|raised| now(py, raised))?;
        return Ok(());
    }
    let exception = g(py, "Exception").map_err(|raised| now(py, raised))?;
    if caught(py, &e, &exception)? {
        return Ok(());
    }
    Err(e)
}

#[pyfunction]
#[pyo3(name = "_drop")]
fn drop_run<'py>(py: Python<'py>, run: Obj<'py>) -> PyResult<()> {
    if g(py, "_runs")?.contains(&run)? {
        g(py, "_runs")?.call_method1("remove", (&run,))?;
    }
    Ok(())
}

#[pyfunction]
#[pyo3(signature = (run, phone_online = Given::Missing), text_signature = "(run, phone_online=True)")]
#[doc = "(summary, status) once the run is over, None while it is still working.\n\n\
status is `complete` when the iOS agent finished its task, otherwise how\n\
it ended: `incomplete`, `error`, `timeout` or `stopped`. Call it until it\n\
answers. phone_online=False (the link lost the phone) ends a run at once.\n"]
fn outcome<'py>(py: Python<'py>, run: Obj<'py>, phone_online: Given<'py>) -> PyResult<Obj<'py>> {
    let phone_online = match phone_online {
        Given::Value(value) => value,
        Given::Missing => boolean(py, true),
    };
    let pair = |summary: Obj<'py>, status: Obj<'py>| -> PyResult<Obj<'py>> { Ok(PyTuple::new(py, [summary, status])?.into_any()) };
    let proc = run.get_item("subprocess")?;
    // if proc.poll() is None or run.get("restarting") or run["subprocess"] is not proc:
    if proc.call_method0("poll")?.is_none()
        || run.call_method1("get", ("restarting",))?.is_truthy()?
        || !run.get_item("subprocess")?.is(&proc)
    {
        if !phone_online.is_truthy()? && !run.get_item("stopped")?.is_truthy()? {
            // Notes first: the run is over for good once it is stopped
            let notes = or(g(py, "_milestone_notes")?.call1((&run,))?, || {
                Ok(lit(py, "nothing was recorded before the phone went away"))
            })?;
            g(py, "stop")?.call1((&run,))?;
            // the phone went away, nobody stopped it
            run.set_item("stopped", false)?;
            g(py, "_drop")?.call1((&run,))?;
            let summary = Fmt::new(py)
                .s("The phone disconnected while ios_agent was working.\n\nRecorded before it stopped:\n")
                .v(&notes)?
                .done()?;
            return pair(summary, lit(py, "error"));
        }
        if monotonic(py)?.rich_compare(run.get_item("deadline")?, CompareOp::Le)?.is_truthy()? {
            return Ok(none(py));
        }
        let notes = or(g(py, "_milestone_notes")?.call1((&run,))?, || {
            Ok(lit(py, "nothing was recorded before the time limit"))
        })?;
        g(py, "stop")?.call1((&run,))?;
        // it ran out of time, nobody stopped it
        run.set_item("stopped", false)?;
        g(py, "_drop")?.call1((&run,))?;
        let summary = Fmt::new(py)
            .s("ios_agent ran out of time (")
            .v(&g(py, "TIMEOUT_SEC")?.floor_div(60)?)?
            .s(" min) before it finished.\n\nRecorded before it stopped:\n")
            .v(&notes)?
            .done()?;
        return pair(summary, lit(py, "timeout"));
    }

    let notes = g(py, "_milestone_notes")?.call1((&run,))?;
    g(py, "_drop")?.call1((&run,))?;
    if run.call_method1("get", ("stopped",))?.is_truthy()? {
        return pair(lit(py, "Stopped by user"), lit(py, "stopped"));
    }
    let loaded = (|| -> PyResult<Obj<'py>> {
        let loads = g(py, "json")?.getattr("loads")?;
        let text = run
            .get_item("result_file")?
            .call_method("read_text", (), Some(&kwargs(py, &[("encoding", &lit(py, "utf-8"))])?))?;
        loads.call1((text,))
    })();
    let result = match loaded {
        Ok(result) => result,
        Err(e) => {
            return except_kinds(py, e, || pair_of(py, "OSError", "ValueError"), |_| {
                let summary = Fmt::new(py)
                    .s("ios_agent exited with code ")
                    .v(&proc.getattr("returncode")?)?
                    .s(" without a report.\n\n")
                    .v(&g(py, "_tail")?.call1((run.get_item("log_file")?,))?)?
                    .done()?;
                pair(summary, lit(py, "error"))
            });
        }
    };

    let str_ = g(py, "str")?;
    let status = str_.call1((or(result.call_method1("get", ("status",))?, || Ok(lit(py, "error")))?,))?;
    let str_ = g(py, "str")?;
    let message = str_.call1((or(result.call_method1("get", ("message",))?, || Ok(lit(py, "")))?,))?;
    let mut message = or(message.call_method0("strip")?, || Ok(lit(py, "no message")))?;
    if eq(&status, "success")? {
        let length = g(py, "len")?.call1((&message,))?;
        if length.rich_compare(g(py, "_SHORT_REPORT_CHARS")?, CompareOp::Lt)?.is_truthy()? && notes.is_truthy()? {
            let more = lit(py, "\n\nRecorded during the run:\n").add(&notes)?;
            message = add_in_place(&message, &more)?;
        }
        return pair(message, lit(py, "complete"));
    }
    if notes.is_truthy()? {
        let more = lit(py, "\n\nRecorded before it stopped:\n").add(&notes)?;
        message = add_in_place(&message, &more)?;
    }
    pair(message, status)
}

// ---------------------------------------------------------------------------
// The lines of ios_agent.py, in order
// ---------------------------------------------------------------------------

/// `key = value` at the top of ios_agent.py: the module's own dict takes it.
fn store<'py>(m: &Bound<'py, PyModule>, key: &str, value: impl IntoPyObject<'py>) -> PyResult<()> {
    m.dict().set_item(PyString::intern(m.py(), key), value)
}

/// ios_agent.py's __file__, as it was: the extension's folder, then
/// mac/controller/tool/ios_agent.py, a str made in Rust.
fn agent_file(py: Python<'_>) -> PyResult<String> {
    let file = crate::native_dir(py)?.join("mac").join("controller").join("tool").join("ios_agent.py");
    Ok(file.to_string_lossy().into_owned())
}

/// `int(os.environ.get(<name>, <fallback>))`: int read first, then
/// os.environ.get.
fn env_int<'py>(py: Python<'py>, name: &str, fallback: &str) -> PyResult<Obj<'py>> {
    let int_ = g(py, "int")?;
    let get = g(py, "os")?.getattr("environ")?.getattr("get")?;
    int_.call1((get.call1((name, fallback))?,))
}

/// Runs the lines of ios_agent.py after its import lines, in their order,
/// and binds what each one makes on the module. The loader calls it once,
/// right after it binds the imported names, and then deletes it.
#[pyfunction]
#[pyo3(pass_module, name = "_build")]
fn build(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = m.py();
    let since_3_13 = py.version_info() >= (3, 13);
    // _REPO_ROOT = Path(__file__).resolve().parents[4]
    let path = g(py, "Path")?;
    let root = path.call1((agent_file(py)?,))?.call_method0("resolve")?.getattr("parents")?.get_item(4)?;
    store(m, "_REPO_ROOT", root)?;
    // _IOS_SCRATCHPAD = _REPO_ROOT / "AutoCua" / "ios" / "scratchpad"
    let scratchpad = g(py, "_REPO_ROOT")?.div("AutoCua")?.div("ios")?.div("scratchpad")?;
    store(m, "_IOS_SCRATCHPAD", scratchpad)?;
    // _CHILD = Path(__file__).resolve().parent / "ios_agent_child.py"
    let path = g(py, "Path")?;
    let here = path.call1((agent_file(py)?,))?.call_method0("resolve")?.getattr("parent")?;
    store(m, "_CHILD", here.div("ios_agent_child.py")?)?;

    // A connect takes about 15 s, longer when iOS asks for the passcode to turn
    // on Automation Mode: give it 30, then the phone counts as offline.
    store(m, "CHECK_SEC", 30)?;
    // A connect still starting after CHECK_SEC is not thrown away: it carries on
    // quietly (ios_agent's slot reads connecting) and its slot reads empty the
    // moment the phone answers, until this many seconds in. A busy Mac starves the helper
    // processes (a Chrome relaunch by browser_agent took a 1 s step to 25 s), and
    // killing a runner that is seconds from answering made the phone fail for the
    // whole request.
    store(m, "LATE_SEC", env_int(py, "AutoCua_IOS_LATE_SEC", "120")?)?;
    // How often a connected phone is looked at again (a pulled cable, New chat).
    store(m, "WATCH_SEC", 5)?;
    // How long the window's shimmering words stay before the phone replaces them.
    store(m, "SHIMMER_SEC", 4.0)?;
    // The child has its own 100-step cap; this bounds wall-clock.
    store(m, "TIMEOUT_SEC", env_int(py, "AutoCua_IOS_AGENT_TIMEOUT", "900")?)?;
    // A child begins its run (the first line of events.jsonl) in 2 to 3 s. One
    // that has not after START_SEC is started again, once: a start that hung stayed
    // hung for minutes, with nothing in its log.
    store(m, "START_SEC", 20)?;
    // A `done` value shorter than this is almost certainly an activity log, so it
    // is topped up with what the agent recorded along the way.
    store(m, "_SHORT_REPORT_CHARS", 200)?;

    store(m, "_TASK_TEMPLATE", TASK_TEMPLATE)?;

    // class IOSAgentError(Exception), made as the class statement made it:
    // type() given the namespace Python gave its body.
    let bases = PyTuple::new(py, [g(py, "Exception")?])?;
    let namespace = PyDict::new(py);
    namespace.set_item("__module__", g(py, "__name__")?)?;
    namespace.set_item("__qualname__", "IOSAgentError")?;
    if since_3_13 {
        namespace.set_item("__firstlineno__", ERROR_LINE)?;
    }
    namespace.set_item("__doc__", ERROR_DOC)?;
    if since_3_13 {
        namespace.set_item("__static_attributes__", PyTuple::empty(py))?;
    }
    let error = py.get_type::<PyType>().call1(("IOSAgentError", bases, namespace))?;
    store(m, "IOSAgentError", error)?;

    // Every phone link and every run of this process, so none outlives it.
    store(m, "_links", PyList::empty(py))?;
    store(m, "_runs", PyList::empty(py))?;

    store(m, "stop_all", wrap_pyfunction!(stop_all, m)?)?;

    // atexit.register(stop_all)
    let register = g(py, "atexit")?.getattr("register")?;
    register.call1((g(py, "stop_all")?,))?;

    store(m, "_reason", wrap_pyfunction!(reason_of, m)?)?;
    store(m, "_priority", wrap_pyfunction!(priority, m)?)?;
    store(m, "_log", wrap_pyfunction!(log_line, m)?)?;
    store(m, "_close_window", wrap_pyfunction!(close_window, m)?)?;
    store(m, "_stream_up", wrap_pyfunction!(stream_up, m)?)?;
    store(m, "_device_model", wrap_pyfunction!(device_model, m)?)?;

    // class PhoneLink:
    store(m, "PhoneLink", py.get_type::<PhoneLink>())?;

    store(m, "_milestone_notes", wrap_pyfunction!(milestone_notes, m)?)?;
    store(m, "_tail", wrap_pyfunction!(tail, m)?)?;
    store(m, "start", wrap_pyfunction!(start_run, m)?)?;
    store(m, "_spawn", wrap_pyfunction!(spawn, m)?)?;
    store(m, "_end_standby", wrap_pyfunction!(end_standby, m)?)?;
    store(m, "_mind_start", wrap_pyfunction!(mind_start, m)?)?;
    store(m, "stop", wrap_pyfunction!(stop, m)?)?;
    store(m, "_drop", wrap_pyfunction!(drop_run, m)?)?;
    store(m, "outcome", wrap_pyfunction!(outcome, m)?)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Its part of the module
// ---------------------------------------------------------------------------

/// Fills the module that takes ios_agent.py's place with its docstring and
/// _build, which the loader calls once it has bound the import lines' names
/// (see the top of this file), and makes the class look like the one
/// ios_agent.py made.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = m.py();
    let python_name = m.name()?;
    m.setattr("__doc__", MODULE_DOC)?;
    m.add_function(wrap_pyfunction!(build, m)?)?;
    let class = py.get_type::<PhoneLink>();
    as_python_class(&class, &python_name)?;
    class.setattr("__doc__", LINK_DOC)?;
    // What Python 3.13 gave the class statement: its line in ios_agent.py and
    // the attributes its methods set through self, sorted.
    if py.version_info() >= (3, 13) {
        class.setattr("__firstlineno__", LINK_LINE)?;
        let names = PyTuple::new(py, STATIC_ATTRIBUTES.iter().map(|name| PyString::intern(py, name)))?;
        class.setattr("__static_attributes__", names)?;
    }
    let _ = MODULE.set(py, m.clone().unbind());
    Ok(())
}
