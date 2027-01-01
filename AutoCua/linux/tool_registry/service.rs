//! The Linux main driver's tool registry: every tool the computer-use agent
//! can call on Linux, and the LLMManager that hands them to the model.
//!
//! The Rust copy of tool_registry/service.py. Python imports it under its
//! old dotted name, AutoCua.linux.tool_registry.service (tool_registry/
//! __init__.py points that name here), and finds the same names with the
//! same values. The manager it subclasses stays the shared Python one,
//! AutoCua/llm_provider/llm_manager.py, and so does _tool, which builds
//! every tool; data_extraction.live_tools still takes the tools out that a
//! recorded run must not teach.
//!
//! The same design as the iPhone's registry (ios/tool_registry/service.rs,
//! whose helpers this file copies): register() gives the module what never
//! changes (its docstring and its two functions); the loader binds what
//! service.py's import lines bound (data_extraction, _LLMManager,
//! NOTE_TOOLS, REASONING_OPTIONAL, _tool, drop_bundled_terminal,
//! tool_calls_to_steps) and calls _build(), which runs the rest of
//! service.py's lines in their order. Every name a line reads is read from
//! the module at that moment, as Python reads a global, so a patched one is
//! the one used.
//!
//! Python's own rules decide every result, so they are called, not
//! imitated: _tool builds each tool, the scan tool's f-string goes through
//! format(), `+` and `!=` are Python's operators, dict.update joins the
//! defaults and the metaclass makes the class. The objects Python shares
//! stay shared: MAIN_TOOLS[0] is MAIN_REASONING_TOOL, the three defaults
//! maps share their value dicts, and an action tool's description (a
//! constant of _main_tools) is one object in all three tool lists.
//!
//! Linux only: as_jpeg_base64 (the screenshot made JPEG on its way to the
//! model, through PIL, as the Python did) and LLMManager.send_request,
//! which calls it. send_request is a SendRequest object in the class: bound
//! to the instance it is read through (types.MethodType), as a method is,
//! and calling the base class's send_request through super(), with the
//! class it was made in, as Python's zero-argument super() does.

use pyo3::exceptions::{PyKeyError, PyRuntimeError, PyStopIteration, PyTypeError};
use pyo3::ffi;
use pyo3::intern;
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyBytes, PyCFunction, PyDict, PyIterator, PyList, PyString, PyTuple, PyType};

use crate::computer::{type_name, unpack2};
use crate::ios::controller::{except_exception, fstring, import_from, name, text};

/// service.py's docstring.
const MODULE_DOC: &str = concat!(
    "The Linux main driver's tool registry: every tool it can call, and the\n",
    "LLMManager that hands them to the model. The manager itself (providers,\n",
    "retries, fallback, the tool-call parser) is the same on every platform:\n",
    "AutoCua/llm_provider/llm_manager.py. The driver imports everything\n",
    "LLM-related from here.",
);

/// LLMManager's docstring.
const CLASS_DOC: &str = "The shared LLMManager with this platform's tool lists.";

/// The line of service.py the class statement is on: the class's
/// __firstlineno__ from Python 3.13.
const CLASS_LINE: i32 = 356;

/// A str constant of a function: made once, then the same object at every
/// call, as a Python function's constants are. Not interned: Python interns
/// only the constants that look like names, and those are made with
/// PyString::intern here.
macro_rules! constant {
    ($py:expr, $text:expr) => {{
        static TEXT: PyOnceLock<Py<PyString>> = PyOnceLock::new();
        TEXT.get_or_init($py, || PyString::new($py, $text).unbind()).bind($py)
    }};
}

/// An argument given, or left to its default.
enum Given<'py> {
    Value(Bound<'py, PyAny>),
    Missing,
}

impl<'py> FromPyObject<'_, 'py> for Given<'py> {
    type Error = PyErr;

    fn extract(obj: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        Ok(Given::Value(obj.to_owned()))
    }
}

// ---------------------------------------------------------------------------
// Python's displays and statements, as service.py's lines use them
// ---------------------------------------------------------------------------

/// A dict display, `{"key": value, ...}`, in the order given. Its keys are
/// names, so they are the interned strs Python's constants of that kind
/// are (the shared crate::ios::controller::dict does not intern them).
fn display<'py>(py: Python<'py>, items: &[(&str, &Bound<'py, PyAny>)]) -> PyResult<Bound<'py, PyDict>> {
    let built = PyDict::new(py);
    for (key, value) in items {
        built.set_item(PyString::intern(py, key), value)?;
    }
    Ok(built)
}

/// A notes tool's field, `{"type": "string", "description": <text>}`.
fn note_field<'py>(py: Python<'py>, description: &str) -> PyResult<Bound<'py, PyDict>> {
    let description = PyString::new(py, description);
    display(py, &[("type", intern!(py, "string").as_any()), ("description", description.as_any())])
}

/// The keyword part of a call, `key=value`.
fn keyword<'py>(py: Python<'py>, key: &str, value: impl IntoPyObject<'py>) -> PyResult<Bound<'py, PyDict>> {
    let kwargs = PyDict::new(py);
    kwargs.set_item(PyString::intern(py, key), value)?;
    Ok(kwargs)
}

/// `key = value` at the top of service.py: the module's own dict takes it.
fn store<'py>(m: &Bound<'py, PyModule>, key: &str, value: &Bound<'py, PyAny>) -> PyResult<()> {
    m.dict().set_item(PyString::intern(m.py(), key), value)
}

/// A def statement: the function, made now, bound under its name like any
/// other name of the module (a name already there keeps its place).
fn define<'py>(m: &Bound<'py, PyModule>, key: &str, function: Bound<'py, PyCFunction>) -> PyResult<()> {
    store(m, key, function.as_any())
}

/// Whether a comprehension or a generator takes iter() a second time of the
/// iterator it loops over: Python 3.13's code does, 3.12's and 3.14's loop
/// over it as it is.
fn iter_again(py: Python<'_>) -> bool {
    let version = py.version_info();
    version >= (3, 13) && version < (3, 14)
}

/// `{k: v for k, v in MAIN_ACTION_DEFAULTS.items() if k != "reasoning"}`,
/// as Python runs it: MAIN_ACTION_DEFAULTS read now, iter() of its items
/// (taken twice on Python 3.13), each pair unpacked and compared, and the
/// same value objects kept.
fn without_reasoning<'py>(m: &Bound<'py, PyModule>) -> PyResult<Bound<'py, PyDict>> {
    let py = m.py();
    let items = name(m, "MAIN_ACTION_DEFAULTS")?.call_method0(intern!(py, "items"))?;
    let mut pairs = items.try_iter()?;
    if iter_again(py) {
        pairs = pairs.try_iter()?;
    }
    let kept = PyDict::new(py);
    for pair in pairs {
        let (k, v) = unpack2(&pair?)?;
        if k.ne(intern!(py, "reasoning"))? {
            kept.set_item(k, v)?;
        }
    }
    Ok(kept)
}

/// `frozenset(t["name"] for t in <tools>)`: frozenset read first, then the
/// tools, and iter() of them taken before frozenset is called, as Python
/// makes a generator expression.
fn name_set<'py>(m: &Bound<'py, PyModule>, tools: &str) -> PyResult<Bound<'py, PyAny>> {
    let py = m.py();
    let frozenset = name(m, "frozenset")?;
    let tools = name(m, tools)?.try_iter()?;
    let names = Bound::new(py, Names { run: Run::Made(tools.unbind()) })?;
    frozenset.call1((names,))
}

// The generator expression `(t["name"] for t in <tools>)` a name set is
// made from, run as Python runs one. It is made holding iter(<tools>); on
// Python 3.13 its first next() takes iter() of that again (that version's
// generator code does), and each next() takes one tool and gives back
// t["name"]. A StopIteration raised inside becomes RuntimeError("generator
// raised StopIteration"), and once it has ended, at the end of the tools or
// by an error, it stays ended. It has the generator's type name, so a
// frozenset patched in a test sees what it saw before. A plain comment: a
// doc comment would give the class a docstring, and a generator has none.
#[pyclass(name = "generator", module = "builtins")]
struct Names {
    run: Run,
}

/// Where a Names generator is.
enum Run {
    /// Made, not run yet: it holds iter(<tools>).
    Made(Py<PyIterator>),
    /// Running: the iterator its loop takes the tools from.
    Looping(Py<PyIterator>),
    /// Ended.
    Ended,
}

#[pymethods]
impl Names {
    fn __iter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    fn __next__<'py>(&mut self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        // Ended, unless a tool's name comes back.
        let mut tools = match std::mem::replace(&mut self.run, Run::Ended) {
            Run::Made(tools) if iter_again(py) => tools.bind(py).try_iter().map_err(|e| in_generator(py, e))?,
            Run::Made(tools) | Run::Looping(tools) => tools.into_bound(py),
            Run::Ended => return Ok(None),
        };
        let tool = match tools.next() {
            None => return Ok(None),
            Some(tool) => tool.map_err(|e| in_generator(py, e))?,
        };
        let value = tool.get_item(intern!(py, "name")).map_err(|e| in_generator(py, e))?;
        self.run = Run::Looping(tools.unbind());
        Ok(Some(value))
    }

    fn __repr__(slf: &Bound<'_, Self>) -> String {
        format!("<generator object <genexpr> at {:p}>", slf.as_ptr())
    }
}

/// An error leaving a generator's code: a StopIteration becomes
/// RuntimeError("generator raised StopIteration"), with the StopIteration
/// as its __cause__ and its __context__. Any other error goes on as it is.
fn in_generator(py: Python<'_>, e: PyErr) -> PyErr {
    if !e.is_instance_of::<PyStopIteration>(py) {
        return e;
    }
    let error = PyRuntimeError::new_err("generator raised StopIteration");
    error.set_cause(py, Some(e.clone_ref(py)));
    // SAFETY: two live exception instances; PyException_SetContext takes the
    // new reference into_ptr gives it.
    unsafe { ffi::PyException_SetContext(error.value(py).as_ptr(), e.value(py).clone().into_ptr()) };
    error
}

// ---------------------------------------------------------------------------
// class LLMManager(_LLMManager), as a class statement makes it
// ---------------------------------------------------------------------------

/// `class LLMManager(_LLMManager):` and its body, as Python's class
/// statement runs them (builtins.__build_class__): the base read now, a
/// base that is no class replaced by what its __mro_entries__ gives, the
/// metaclass worked out from the bases (no metaclass= is given), its
/// __prepare__ asked for the namespace, the body run in that namespace, and
/// the metaclass called with the name, the bases and the namespace.
fn class_statement<'py>(m: &Bound<'py, PyModule>) -> PyResult<Bound<'py, PyAny>> {
    let py = m.py();
    let class_name = intern!(py, "LLMManager");
    let orig_bases = PyTuple::new(py, [name(m, "_LLMManager")?])?;
    let bases = update_bases(&orig_bases)?;
    // The type of the first base (type when there is none), or a more
    // derived one among the bases' types.
    let first = match bases.len() {
        0 => py.get_type::<PyType>(),
        _ => bases.get_item(0)?.get_type(),
    };
    let meta = calculate_metaclass(first, &bases)?;
    let namespace = match meta.getattr_opt(intern!(py, "__prepare__"))? {
        Some(prepare) => prepare.call1((class_name, &bases))?,
        None => PyDict::new(py).into_any(),
    };
    // SAFETY: a live object.
    if unsafe { ffi::PyMapping_Check(namespace.as_ptr()) } == 0 {
        return Err(PyTypeError::new_err(format!(
            "{}.__prepare__() must return a mapping, not {}",
            upto_200_bytes(&own_type_name(&meta)?),
            upto_200_bytes(&type_name(&namespace)?)
        )));
    }

    // The body: each name it reads is looked up in the namespace first.
    let module_name = load_name(&namespace, m, intern!(py, "__name__"))?;
    namespace.set_item(intern!(py, "__module__"), module_name)?;
    namespace.set_item(intern!(py, "__qualname__"), class_name)?;
    if py.version_info() >= (3, 13) {
        namespace.set_item(intern!(py, "__firstlineno__"), CLASS_LINE)?;
    }
    namespace.set_item(intern!(py, "__doc__"), CLASS_DOC)?;
    for key in [
        intern!(py, "MAIN_TOOLS"),
        intern!(py, "MAIN_TOOLS_FAST"),
        intern!(py, "MAIN_TOOLS_CLAUDE"),
        intern!(py, "SCREEN_TOOLS"),
    ] {
        let value = load_name(&namespace, m, key)?;
        namespace.set_item(key, value)?;
    }
    // def send_request(self, messages: list, annotated_screenshot_base64: Optional[str] = None):
    let send_request = Bound::new(py, SendRequest { module: m.clone().unbind(), class: PyOnceLock::new() })?;
    namespace.set_item(intern!(py, "send_request"), &send_request)?;
    if py.version_info() >= (3, 13) {
        // No method sets an attribute through self: the class has none.
        namespace.set_item(intern!(py, "__static_attributes__"), PyTuple::empty(py))?;
    }

    if !bases.is(&orig_bases) {
        namespace.set_item("__orig_bases__", &orig_bases)?;
    }
    let class = meta.call1((class_name, bases, namespace))?;
    // The method's __class__ cell, which type.__new__ fills for super().
    let _ = send_request.get().class.set(py, class.clone().unbind());
    Ok(class)
}

// LLMManager.send_request (plain comments: a doc comment would become its
// __doc__, which is the method's own docstring, from the getter below):
//
//     def send_request(self, messages: list, annotated_screenshot_base64: Optional[str] = None):
//         """The screenshot goes to the model as JPEG (as_jpeg_base64 above)."""
//         return super().send_request(messages, as_jpeg_base64(annotated_screenshot_base64))
//
// Read through an instance it gives a bound method (types.MethodType), read
// through the class it gives itself, as a function in a class body does.
#[pyclass(frozen, name = "function", module = "builtins")]
struct SendRequest {
    /// The registry module, whose globals (super, as_jpeg_base64) it reads.
    module: Py<PyModule>,
    /// The class it was made in: zero-argument super()'s __class__.
    class: PyOnceLock<Py<PyAny>>,
}

#[pymethods]
impl SendRequest {
    fn __get__<'py>(
        slf: &Bound<'py, Self>,
        instance: Option<&Bound<'py, PyAny>>,
        _owner: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let py = slf.py();
        match instance {
            Some(instance) if !instance.is_none() => {
                py.import("types")?.getattr("MethodType")?.call1((slf, instance))
            }
            _ => Ok(slf.clone().into_any()),
        }
    }

    #[pyo3(signature = (instance, messages, annotated_screenshot_base64 = None))]
    fn __call__<'py>(
        &self,
        py: Python<'py>,
        instance: Bound<'py, PyAny>,
        messages: Bound<'py, PyAny>,
        annotated_screenshot_base64: Option<Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let m = self.module.bind(py);
        let class = match self.class.get(py) {
            Some(class) => class.bind(py).clone(),
            None => return Err(PyRuntimeError::new_err("super(): __class__ cell not found")),
        };
        // super().send_request first, then the argument, as Python evaluates it.
        let method = name(m, "super")?.call1((class, &instance))?.getattr(intern!(py, "send_request"))?;
        let shot = annotated_screenshot_base64.unwrap_or_else(|| py.None().into_bound(py));
        let converted = name(m, "as_jpeg_base64")?.call1((shot,))?;
        method.call1((messages, converted))
    }

    #[getter]
    fn __doc__(&self) -> &'static str {
        "The screenshot goes to the model as JPEG (as_jpeg_base64 above)."
    }

    #[getter]
    fn __name__(&self) -> &'static str {
        "send_request"
    }

    #[getter]
    fn __qualname__(&self) -> &'static str {
        "LLMManager.send_request"
    }

    #[getter]
    fn __module__<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        self.module.bind(py).getattr(intern!(py, "__name__"))
    }
}

/// The screenshot as base64 JPEG. Returns the input unchanged when it is
/// empty, already JPEG, or cannot be decoded (the provider then reports
/// whatever the API says about it, as before).
#[pyfunction]
#[pyo3(pass_module, name = "as_jpeg_base64", signature = (image_base64), text_signature = "(image_base64)")]
fn as_jpeg_base64<'py>(m: &Bound<'py, PyModule>, image_base64: Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py = m.py();
    if !image_base64.is_truthy()? {
        return Ok(image_base64);
    }
    let tried = (|| -> PyResult<Bound<'py, PyAny>> {
        let raw = name(m, "base64")?.getattr(intern!(py, "b64decode"))?.call1((&image_base64,))?;
        // raw[:3], a slice(None, 3, None) as Python makes it
        // SAFETY: three live objects (None, an int, None); a new reference, or NULL with the error set.
        let upto = unsafe {
            let three = 3i32.into_pyobject(py)?;
            Bound::from_owned_ptr_or_err(py, ffi::PySlice_New(ffi::Py_None(), three.as_ptr(), ffi::Py_None()))?
        };
        if raw.get_item(upto)?.eq(PyBytes::new(py, b"\xff\xd8\xff"))? {
            return Ok(image_base64.clone());
        }
        // lazy: coder/minion processes never send images
        let image = import_from(m, "PIL", &["Image"])?.remove(0);
        let open = image.getattr(intern!(py, "open"))?;
        let buffer = name(m, "io")?.getattr(intern!(py, "BytesIO"))?.call1((&raw,))?;
        let mut img = open.call1((buffer,))?;
        let modes = PyTuple::new(py, [intern!(py, "RGBA"), intern!(py, "LA"), intern!(py, "P")])?;
        if modes.contains(img.getattr(intern!(py, "mode"))?)? {
            let new = image.getattr(intern!(py, "new"))?;
            let size = img.getattr(intern!(py, "size"))?;
            let white = PyTuple::new(py, [255i32, 255, 255])?;
            let rgb = new.call1((intern!(py, "RGB"), size, white))?;
            let paste = rgb.getattr(intern!(py, "paste"))?;
            let mask = if img.getattr(intern!(py, "mode"))?.eq(intern!(py, "RGBA"))? {
                img.call_method0(intern!(py, "split"))?.get_item(-1)?
            } else {
                py.None().into_bound(py)
            };
            let kwargs = PyDict::new(py);
            kwargs.set_item(intern!(py, "mask"), mask)?;
            paste.call((&img,), Some(&kwargs))?;
            img = rgb;
        } else if img.getattr(intern!(py, "mode"))?.ne(intern!(py, "RGB"))? {
            img = img.call_method1(intern!(py, "convert"), (intern!(py, "RGB"),))?;
        }
        let out = name(m, "io")?.getattr(intern!(py, "BytesIO"))?.call0()?;
        let save = img.getattr(intern!(py, "save"))?;
        let kwargs = PyDict::new(py);
        kwargs.set_item(intern!(py, "format"), intern!(py, "JPEG"))?;
        kwargs.set_item(intern!(py, "quality"), name(m, "JPEG_QUALITY")?)?;
        kwargs.set_item(intern!(py, "subsampling"), name(m, "JPEG_SUBSAMPLING")?)?;
        save.call((&out,), Some(&kwargs))?;
        let encode = name(m, "base64")?.getattr(intern!(py, "b64encode"))?;
        let value = out.call_method0(intern!(py, "getvalue"))?;
        encode.call1((value,))?.call_method1(intern!(py, "decode"), ("utf-8",))
    })();
    match tried {
        Ok(value) => Ok(value),
        // except Exception as e: print(f"..."); return image_base64
        Err(e) => except_exception(m, e, |e| {
            let print = name(m, "print")?;
            let line = fstring(py, &[
                &text(py, "Screenshot JPEG conversion skipped ("),
                e.value(py).as_any(),
                &text(py, "); sending it as captured"),
            ])?;
            print.call1((line,))?;
            Ok(image_base64.clone())
        }),
    }
}

/// The bases as a class statement takes them: a base that is no class but
/// has __mro_entries__ is replaced by the tuple that gives (called with the
/// bases as written). The same tuple when nothing is replaced.
fn update_bases<'py>(orig_bases: &Bound<'py, PyTuple>) -> PyResult<Bound<'py, PyTuple>> {
    let py = orig_bases.py();
    let mut replaced: Option<Vec<Bound<'py, PyAny>>> = None;
    for (index, base) in orig_bases.iter().enumerate() {
        if !base.is_instance_of::<PyType>() {
            if let Some(entries) = base.getattr_opt(intern!(py, "__mro_entries__"))? {
                let entries = entries.call1((orig_bases,))?;
                let entries = entries
                    .cast::<PyTuple>()
                    .map_err(|_| PyTypeError::new_err("__mro_entries__ must return a tuple"))?;
                replaced.get_or_insert_with(|| orig_bases.iter().take(index).collect()).extend(entries.iter());
                continue;
            }
        }
        if let Some(kept) = &mut replaced {
            kept.push(base);
        }
    }
    match replaced {
        Some(kept) => PyTuple::new(py, kept),
        None => Ok(orig_bases.clone()),
    }
}

/// The metaclass a class statement uses when none is given: of `first` and
/// the bases' types, the one that is a subclass of all the others, or
/// Python's TypeError when there is none.
fn calculate_metaclass<'py>(first: Bound<'py, PyType>, bases: &Bound<'py, PyTuple>) -> PyResult<Bound<'py, PyType>> {
    // SAFETY: two live type objects.
    let subtype = |a: &Bound<'py, PyType>, b: &Bound<'py, PyType>| unsafe { ffi::PyType_IsSubtype(a.as_type_ptr(), b.as_type_ptr()) != 0 };
    let mut winner = first;
    for base in bases.iter() {
        let kind = base.get_type();
        if subtype(&winner, &kind) {
            continue;
        }
        if subtype(&kind, &winner) {
            winner = kind;
            continue;
        }
        return Err(PyTypeError::new_err(
            "metaclass conflict: the metaclass of a derived class must be a (non-strict) subclass of the metaclasses of all its bases",
        ));
    }
    Ok(winner)
}

/// A name the class body reads (LOAD_NAME): the class namespace first (a
/// dict looked up as a dict, any other mapping by `[]`, KeyError meaning
/// not there), then the module's globals and the builtins.
fn load_name<'py>(namespace: &Bound<'py, PyAny>, m: &Bound<'py, PyModule>, key: &Bound<'py, PyString>) -> PyResult<Bound<'py, PyAny>> {
    let py = m.py();
    let found = match namespace.cast_exact::<PyDict>() {
        Ok(dict) => dict.get_item(key)?,
        Err(_) => match namespace.get_item(key) {
            Ok(value) => Some(value),
            Err(e) if e.is_instance_of::<PyKeyError>(py) => None,
            Err(e) => return Err(e),
        },
    };
    match found {
        Some(value) => Ok(value),
        None => name(m, key.to_str()?),
    }
}

/// A class's own name as CPython's error texts give it (its tp_name): the
/// name of a class made in Python, the dotted C name of a built-in type
/// (crate::computer::type_name gives this for the type of a value).
fn own_type_name(kind: &Bound<'_, PyType>) -> PyResult<String> {
    let name: String = kind.getattr("__name__")?.extract()?;
    // SAFETY: a live type object.
    let flags = unsafe { ffi::PyType_GetFlags(kind.as_type_ptr()) };
    if flags & ffi::Py_TPFLAGS_HEAPTYPE != 0 {
        return Ok(name);
    }
    let module: String = kind.getattr("__module__")?.extract()?;
    Ok(if module == "builtins" { name } else { format!("{module}.{name}") })
}

/// `%.200s` in CPython's error texts: at most 200 bytes of the text, a
/// character cut in two shown as U+FFFD.
fn upto_200_bytes(text: &str) -> String {
    let bytes = text.as_bytes();
    String::from_utf8_lossy(&bytes[..bytes.len().min(200)]).into_owned()
}

// ---------------------------------------------------------------------------
// The module's functions
// ---------------------------------------------------------------------------

/// The MAIN DRIVER's registry - one tool per action type. route_action and
/// the frontend's tool-flow map key on these names and fields, so they must
/// never drift.
///
/// Descriptions are the system prompt's OWN tool text, copied verbatim from
/// <Tool_Capability> / <os_interaction> / <task_completion> - the prompt stays
/// the source of truth (it is user-managed and never edited from here); this
/// just puts the same words where a native tool call can read them. Built
/// twice, each with NO per-call params (`track` stays {}) and a dedicated
/// notes tool in front: quality mode `reasoning` (thinking optional, memory +
/// next_goal every step), fast mode `memory` (one text).
///
/// Linux-specific vs the Windows registry: `input`/`typewrite` carry `value`
/// (not `text`) as on macOS. The macOS `drag_drop` tool is deliberately not
/// offered on Linux.
///
/// While the dataset recorder is on, live_tools withholds the tools a
/// recorded run must not teach (data_extraction.OFF_TOOLS).
#[pyfunction]
#[pyo3(pass_module, name = "_main_tools", signature = (track, notes = None), text_signature = "(track, notes=None)")]
fn main_tools<'py>(
    m: &Bound<'py, PyModule>,
    track: Bound<'py, PyAny>,
    notes: Option<Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let py = m.py();
    // notes = [notes] if notes else []
    let notes = match notes {
        Some(notes) if notes.is_truthy()? => PyList::new(py, [notes])?,
        _ => PyList::empty(py),
    };
    // return data_extraction.live_tools(notes + [...]): data_extraction and
    // its live_tools are read first, as Python evaluates the call.
    let live_tools = name(m, "data_extraction")?.getattr(intern!(py, "live_tools"))?;
    // _tool(<name>, {<params>}, <description>, track=track), in Python's
    // order: _tool read when its call comes (as a function reads a global),
    // then the params, then the description.
    let tool = |tool_name: &str,
                params: &dyn Fn() -> PyResult<Bound<'py, PyDict>>,
                description: Desc<'_, 'py>|
     -> PyResult<Bound<'py, PyAny>> {
        let make = name(m, "_tool")?;
        let params = params()?;
        let description = match description {
            Desc::Constant(constant) => constant.clone().into_any(),
            // f'...({", ".join(SCREEN_TOOLS)})...': SCREEN_TOOLS read now.
            Desc::ScreenTools(before, after) => {
                let joined = PyString::new(py, ", ").call_method1(intern!(py, "join"), (name(m, "SCREEN_TOOLS")?,))?;
                fstring(py, &[&text(py, before), &joined, &text(py, after)])?
            }
        };
        make.call((PyString::intern(py, tool_name), params, description), Some(&keyword(py, "track", &track)?))
    };
    let actions = PyList::new(py, [
        // -- <Tool_Capability> ------------------------------------------------
        tool("switch_app", &|| Ok(display(py, &[("id", display(py, &[("type", intern!(py, "integer").as_any())])?.as_any())])?), Desc::Constant(constant!(py, concat!(
                "Bring an app from <switch_app> on top, by its id there ([2], [3] and on). That is all it does: it opens and closes nothing. To open an app, use `shell`.\n",
                "    1. Example: switch_app {\"id\": 2}",
            ))))?,
        tool("push_screen", &|| Ok(display(py, &[("value", display(py, &[("type", intern!(py, "string").as_any())])?.as_any())])?), Desc::Constant(constant!(py, concat!(
                "Agent screen only. Ask the user to take the Agent screen and do one thing there with their own hands. The user sees `value` above the chat box with Yes and No. The run holds here, with no time limit, until they answer.\n",
                "    1. When to ask:\n",
                "      1. You are stuck: your clicks or typing change nothing on the screen (a canvas that ignores your typewrite, for one), and a different way changed nothing either: keys in place of the click, typewrite in place of input. Do not keep repeating it, and do not end the task over it: call push_screen.\n",
                "      2. Only the user can do it, with their own hands: type a password that <user_request> does not give, pass a captcha.\n",
                "      3. The user said they will do it themselves, in <user_request> or in their reply to ask_user (\"leave that to me\", \"I'll fill it in\"), and it is something on the Agent screen.\n",
                "    2. Not for a missing detail: when you can do the step and only do not know what to put, ask with ask_user. A password is the one exception: never ask for one, hand the screen over.\n",
                "    3. Yes: the user's own screen shows the Agent screen, they work there with their own mouse and keyboard, then click the white button at the bottom there. The reply says they handed it back: look at the screen again and check that it was done, do not redo what they did, and go on with the rest of <user_request>. When it was not done, call push_screen once more, saying what is still missing; when it is still not done after that, end with `done` saying what is left.\n",
                "    4. No: the reply says so. End with `done`: tell the user this cannot be done on the Agent screen, and recommend Full control (their own screen) for it, to avoid mistakes.\n",
                "    5. `value`: Markdown, one short line: why you ask (what stops you, or that they said they will do it), then exactly what the user is to do there, in the screen's own names. The app adds how to take the screen and hand it back: do not write that.\n",
                "    6. A step of its own: no other action with it.\n",
                "    7. Examples:\n",
                "      1. push_screen {\"value\": \"My typing does not go into the white **Signature** box of the form. Please sign there.\"}\n",
                "      2. push_screen {\"value\": \"**Thunderbird** asks for your password. Please sign in.\"}\n",
                "      3. push_screen {\"value\": \"You said you will fill in the **Phone number** yourself. Please type it in the form.\"}",
            ))))?,
        tool("ask_user", &|| Ok(display(py, &[("value", display(py, &[("type", intern!(py, "string").as_any())])?.as_any())])?), Desc::Constant(constant!(py, concat!(
                "Agent screen only. Ask the user for something you need to know and cannot find out yourself. They answer in their own words. The run holds here, with no time limit, until they answer.\n",
                "    1. The user sees `value` above the chat box and writes the answer there. Nothing runs. (When you need them to do something on the Agent screen themselves, not to tell you something, use push_screen.)\n",
                "    2. When to ask: only for what blocks <user_request> and only the user can settle. You are not a chat bot.\n",
                "      1. Something is missing that only they know: a required field of a form, or a step, needs a detail that neither <user_request> nor the screen gives (a name, a date, a code, which of several files). Never make one up: say what is missing and where, and ask what to put. Several missing at once (three fields of one form): ask for all of them in the one question. Never ask for a password: they type it themselves, on the screen you hand them with push_screen.\n",
                "      2. A request that can be read more than one way, when the screen cannot settle it.\n",
                "      3. Their yes to a step that cannot be undone (delete for good, send, pay) that <user_request> does not ask for: what it asks for, you do without asking.\n",
                "      4. An app that `shell` says was not started here because it is open on the user's own screen: ask them to close it there, so that you can start it here, or to do that step in it themselves on their own screen. Name the app and the step.\n",
                "      5. Everything else you settle yourself, from the request and the screen, without asking. A field the form does not require, and that <user_request> gives nothing for: leave it empty, with no question and no guess. A choice that is yours to make (a file's name, where to save it): make it.\n",
                "    3. Be specific: one question per call, with everything they need to answer it in one message, in the screen's own names and numbers. When you can see the likely answers, name them in the question.\n",
                "    4. The reply is ground truth: \"User replied: ...\". It fills the gap and nothing more: go on with the same <user_request> from where you stopped. By what it says:\n",
                "      1. To stop, or a No to a step you asked their yes for: do not do it, and end with `done`.\n",
                "      2. To leave one thing out (leave a field empty, skip a file): leave it out and go on with the rest.\n",
                "      3. To choose it yourself: choose. A value of your own is right only then.\n",
                "      4. That they will do it themselves (\"leave that to me\", \"I'll fill it in\", \"let me do it\"): neither a stop nor a skip. When it is something on the Agent screen (a form open there), they want the screen for it: hand it to them with push_screen, its `value` exactly what they are to do there, in the screen's own names (the fields to fill). When it is a step in an app on their own screen (2.4), there is nothing to hand over: leave that step to them, go on with the rest, and say in `done` what is left to them.\n",
                "      5. No answer came (the reply says nobody is here to answer, or that the user sent none): do not ask again. Do what can still be done without it, and say in `done` what is missing.\n",
                "    5. Never ask again about what is answered, nor the same thing in other words, and never a chain of guesses: when something is still open after the reply, settle it from the request and the screen, or end with `done` saying what is missing.\n",
                "    6. A step of its own: no other action with it. Whatever else is in the same step is not run: decide it again with the answer.\n",
                "    7. `value`: Markdown (the chat renders it), one short line: the question.\n",
                "    8. Examples:\n",
                "      1. ask_user {\"value\": \"You asked me to delete **the first file**. Do you mean **report.pdf**, first in the Trash, or **notes.txt**, first on the Desktop?\"}\n",
                "      2. ask_user {\"value\": \"The form needs a **Phone number**, and your request does not give one. What should I put there?\"}\n",
                "      3. ask_user {\"value\": \"The form needs a **Phone number** and a **Date of birth**, and your request gives neither. What should I put in each?\"}",
            ))))?,
        tool("wait", &|| Ok(display(py, &[("value", display(py, &[("type", intern!(py, "string").as_any())])?.as_any())])?), Desc::Constant(constant!(py, concat!(
                "Pause execution to allow UI loading or to trigger a fresh screen scan.\n",
                "    2. Example: wait {\"value\": \"2\"}",
            ))))?,
        tool("scan", &|| Ok(display(py, &[("value", display(py, &[("type", intern!(py, "string").as_any()), ("enum", PyList::new(py, [intern!(py, "on"), intern!(py, "off")])?.as_any())])?.as_any())])?), Desc::ScreenTools(concat!(
                "Switch the screen scan on or off. The scan is on by default, and every new user request starts with it on. A switch takes effect from the next step.\n",
                "    1. off: use it when the next steps only run through `shell` (bash commands) and the other tools that need no screen (web, sub-agents, scratchpad, todo). Every scanned step sends a screenshot and an <element_tree>; with scan off neither is sent, which cuts the input tokens and saves money, and the screen tools (",
            ), concat!(
                ") are removed. Turn it off once your last screen action was judged on a screenshot.\n",
                "    2. Keep it off for as long as the following steps do not need the screen.\n",
                "    3. on: switch it on in the step before one that needs the screen (a click, a key, a visual check). From the next step the screenshot, the <element_tree> and every tool are back.\n",
                "    4. Example: scan {\"value\": \"off\"}",
            )))?,
        tool("web", &|| Ok(display(py, &[("value", display(py, &[("type", intern!(py, "string").as_any())])?.as_any())])?), Desc::Constant(constant!(py, concat!(
                "Delegate to a specialized AI to fetch real-time information and provide data at runtime. Use this for speed instead of manual browsing.\n",
                "    2. Example: web {\"value\": \"financial result of nvidia Q4 2025\"}",
            ))))?,
        tool("sub_agent", &|| Ok(display(py, &[("agent_type", display(py, &[("type", intern!(py, "string").as_any()), ("enum", PyList::new(py, [intern!(py, "coder_agent"), intern!(py, "browser_agent"), intern!(py, "android_agent")])?.as_any())])?.as_any()), ("value", display(py, &[("type", intern!(py, "string").as_any())])?.as_any())])?), Desc::Constant(constant!(py, concat!(
                "Start a sub-agent on a task. It works in parallel while you carry on. It takes the first empty slot of its type in <sub_agents>, and the result names its id. When every slot of its type is busy, nothing starts: wait for one of them to finish (agent_wait).\n",
                "    1. `agent_type`:\n",
                "      1. `coder_agent`: complex coding and multi-step shell work. Up to 4 at once (ids 1-4).\n",
                "      2. `browser_agent`: acts on websites in its own Chrome browser (navigate, click, fill forms). Up to 4 at once (ids 5-8), each in a tab of its own. Its Chrome window can open in front of your app. Check <sub_agents>: while a browser_agent reads running, never touch that window, and bring your own app back on top with switch_app when it is in <switch_app>. It runs on the agent's own Chrome profile, not the person's browser, so the person's signed-in accounts are not there: buying and anything that needs their accounts stay with you.\n",
                "      3. `android_agent`: works on the person's Android phone, plugged into this computer by USB: opens its apps, taps, types, scrolls and reads its screen. One slot: id 9. Only while it reads empty; `connecting` means the phone is still being checked.\n",
                "    2. `value`: the full instruction. It is all the sub-agent gets, so make it self-contained.\n",
                "    3. Example: sub_agent {\"agent_type\": \"coder_agent\", \"value\": \"instruction\"}",
            ))))?,
        tool("agent_wait", &|| Ok(display(py, &[("agent_type", display(py, &[("type", intern!(py, "string").as_any()), ("enum", PyList::new(py, [intern!(py, "coder_agent"), intern!(py, "browser_agent"), intern!(py, "android_agent")])?.as_any())])?.as_any()), ("agent_id", display(py, &[("type", intern!(py, "integer").as_any())])?.as_any()), ("value", display(py, &[("type", intern!(py, "string").as_any())])?.as_any())])?), Desc::Constant(constant!(py, concat!(
                "Hold the pipeline until one sub-agent finishes. Use it only when your next step needs its report, when every slot of the type you need is busy, or before done.\n",
                "    1. `agent_type` and `agent_id`: the sub-agent to hold for, as its slot in <sub_agents> shows them.\n",
                "    2. If another sub-agent finishes first, the hold ends with that report; call agent_wait again to keep holding.\n",
                "    3. Example: agent_wait {\"agent_type\": \"coder_agent\", \"agent_id\": 1, \"value\": \"Reason\"}",
            ))))?,
        tool("shell", &|| Ok(display(py, &[("value", display(py, &[("type", intern!(py, "string").as_any())])?.as_any())])?), Desc::Constant(constant!(py, concat!(
                "Run a shell (bash) command for fast execution to achieve the goal. It is also how you open an app and drive one.\n",
                "    1. Open an app:\n",
                "      1. Start it by its id in your first step, with the search for its id behind it in the same command: `gtk-launch google-chrome || (IFS=:; p=~/.local/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}; for d in $p; do grep -Hsm1 '^Name=' $d/applications/*.desktop; done) | sed 's|^[^:]*/||; s|[.]desktop:Name=|: |' | grep -i chrome`. Ids look like google-chrome, firefox_firefox, org.gnome.TextEditor.\n",
                "      2. It prints nothing when it works: the app is started, wait 3 seconds for it to load.\n",
                "      3. \"gtk-launch: no such application ...\" means the id is not exact, and the search ran: the other lines of the reply are the installed apps with that text in their id or name, one a line as `<id>: <name>` (org.gnome.TextEditor: Text Editor). Snap and Flatpak apps are in it too (firefox_firefox: Firefox). Start the app by the id shown: `gtk-launch firefox_firefox`\n",
                "    2. Already open, or behind another window: bring it on top with switch_app when it is in <switch_app>, before starting it again. gtk-launch on an open app brings its window back in some apps and opens a second window in others.\n",
                "    3. A file or a folder: `xdg-open \"<path>\"` opens it in its default app (`xdg-open ~/Downloads` shows that folder in Files), and `gtk-launch <id> \"<path>\"` in the app you name (`gtk-launch org.gnome.TextEditor ~/notes.txt`).\n",
                "    4. Drive an app from the shell, when that is faster than its GUI:\n",
                "      1. Its command line: `<program> --help` lists what it takes. `firefox --new-tab \"<url>\"` opens a page in a new tab, `nautilus --select \"<path>\"` shows a file selected in Files.\n",
                "      2. A program that opens a window: run it as `setsid -f <program> <arguments> >/dev/null 2>&1`, or the shell waits until the program ends.\n",
                "      3. D-Bus, for an app that is running: `gdbus introspect --session --dest <bus name> --object-path <path>` lists what it takes, and `gdbus call --session --dest <bus name> --object-path <path> --method <interface>.<method> <arguments>` calls it.\n",
                "      4. End with a command whose output checks the result (`&& echo opened`, `ls -l \"<file>\"`).\n",
                "    5. Example:\n",
                "      1. shell {\"value\": \"gtk-launch org.gnome.Calculator || (IFS=:; p=~/.local/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}; for d in $p; do grep -Hsm1 '^Name=' $d/applications/*.desktop; done) | sed 's|^[^:]*/||; s|[.]desktop:Name=|: |' | grep -i calculator\"}\n",
                "      2. shell {\"value\": \"setsid -f firefox --new-tab \\\"https://www.youtube.com\\\" >/dev/null 2>&1 && echo opened\"}\n",
                "      3. shell {\"value\": \"xdg-open \\\"$HOME/Documents/report.pdf\\\"\"}\n",
                "      4. shell {\"value\": \"gio trash --empty\"}",
            ))))?,
        tool("todo_list", &|| Ok(display(py, &[("value", display(py, &[("type", intern!(py, "string").as_any())])?.as_any())])?), Desc::Constant(constant!(py, "Create the ToDo task list (iteration 1 by default; you may also create/expand it later if complexity emerges). See <todo_capability>. To re-word one line, use `rewrite_todo`.")))?,
        tool("update_todo", &|| Ok(display(py, &[("value", display(py, &[("type", intern!(py, "string").as_any())])?.as_any())])?), Desc::Constant(constant!(py, concat!(
                "Tasks are auto-numbered #1, #2, #3, etc. when saved.\n",
                "    1. Update (only after confirmed complete via <agent_history> and the effect is visible in the latest input - image or any relevant tag; one item per call)\n",
                "    2. Example: update_todo {\"value\": \"1\"}",
            ))))?,
        tool("rewrite_todo", &|| Ok(display(py, &[("line", display(py, &[("type", intern!(py, "string").as_any())])?.as_any()), ("value", display(py, &[("type", intern!(py, "string").as_any())])?.as_any()), ("reason", display(py, &[("type", intern!(py, "string").as_any())])?.as_any())])?), Desc::Constant(constant!(py, concat!(
                "Replace ONE ToDo line, by its number, when the screen or a result shows its proof cannot work here - the last option, only after the line could not be proved as written (see <todo_capability>).\n",
                "    1. Format: rewrite_todo {\"line\": \"<task_number>\", \"value\": \"- [ ] <part>: <what will show that it holds>\", \"reason\": \"<in a few words: what the screen or the result showed that the line does not say>\"}\n",
                "    2. `value` is the new line in the ToDo's own format, and it must always point at <user_request>, never drift from it: the part stays in the request's words, only what proves it changes, never to make the line easier to tick.\n",
                "    3. The line keeps its number and is open again, with your reason shown beside it; the other lines keep their numbers. An empty `value` removes the line: only for a line the request never asked for.\n",
                "    4. Example: rewrite_todo {\"line\": \"2\", \"value\": \"- [ ] saved as a PDF: ls -l lists report.pdf in ~/Downloads\", \"reason\": \"the app shows no message after the export\"}",
            ))))?,
        tool("scratchpad", &|| Ok(display(py, &[("value", display(py, &[("type", intern!(py, "string").as_any())])?.as_any())])?), Desc::Constant(constant!(py, concat!(
                "Record a verified checkpoint or any critical fact (file path, metric, finding). Follow <scratchpad> rules.\n",
                "    1. Write `value` in Markdown - inline only (`**bold**`, backticks), never a line break.\n",
                "    2. Example: scratchpad {\"value\": \"**Key metric:** Disney+ revenue (Q3 2025) = **$2.1B**\"}",
            ))))?,
        tool("skills", &|| Ok(display(py, &[("action", display(py, &[("type", intern!(py, "string").as_any()), ("enum", PyList::new(py, [intern!(py, "load"), intern!(py, "remove")])?.as_any())])?.as_any()), ("id", display(py, &[("type", intern!(py, "integer").as_any())])?.as_any())])?), Desc::Constant(constant!(py, concat!(
                "Load a skill, or offload it. <skills> lists the skill files by [id] with their size. A loaded skill's text comes once into your history, with the result of this call, as <skill name=\"...\">, and stays there for every step until you remove it.\n",
                "    1. Format: skills {\"action\": \"<load|remove>\", \"id\": <id_from_skills>}\n",
                "    2. Load the one whose name is about what you are going to do, before the first step of that part. Examples, with a 3D skill listed as [1]:\n",
                "      1. skills {\"action\": \"load\", \"id\": 1} - before you build something in 3D\n",
                "      2. skills {\"action\": \"remove\", \"id\": 1} - once it is built: its text is dropped from your history and the context is free again\n",
                "    3. A loaded skill is never compressed, so offload each one as soon as its part of the work is done. It can be loaded again.\n",
                "    4. One 3D skill at a time: loading the one of another site removes the one before it.\n",
                "    5. <browser_guidelines> and <domain_knowledge> are not skills: they come with the app in front and go with it on their own, have no id, and this tool does not touch them.",
            ))))?,

        // -- <os_interaction> -------------------------------------------------
        tool("left_click", &|| Ok(display(py, &[("id", display(py, &[("type", intern!(py, "integer").as_any())])?.as_any()), ("clicks", display(py, &[("type", intern!(py, "integer").as_any())])?.as_any())])?), Desc::Constant(constant!(py, concat!(
                "left mouse click. clicks=1: single click, clicks=2: double click (open files/folders), clicks=3: triple click (a whole paragraph).\n",
                "    1. Example: left_click {\"id\": 8, \"clicks\": 2}\n",
                "    2. Sequence example: left_click {\"id\": 9, \"clicks\": 1}, left_click {\"id\": 10, \"clicks\": 1}",
            ))))?,
        tool("right_click", &|| Ok(display(py, &[("id", display(py, &[("type", intern!(py, "integer").as_any())])?.as_any())])?), Desc::Constant(constant!(py, concat!(
                "right mouse click, open context menu/options.\n",
                "    1. Example: right_click {\"id\": 9}",
            ))))?,
        tool("input", &|| Ok(display(py, &[("id", display(py, &[("type", intern!(py, "integer").as_any())])?.as_any()), ("value", display(py, &[("type", intern!(py, "string").as_any())])?.as_any())])?), Desc::Constant(constant!(py, concat!(
                "Insert text into an element (the whole string lands at once, exactly as given).\n",
                "    1. Auto-deletes existing text first.\n",
                "    2. `enter` must be sent separately when needed (e.g., email 'From', 'To', 'Search' fields).\n",
                "      1. Scenario: input + enter + input.\n",
                "    3. If the text does not appear (a field that refuses inserted text, or one box per character), left_click the field and use typewrite instead.\n",
                "    4. Example: input {\"id\": 9, \"value\": \"hi, how are you\"}",
            ))))?,
        tool("typewrite", &|| Ok(display(py, &[("value", display(py, &[("type", intern!(py, "string").as_any())])?.as_any())])?), Desc::Constant(constant!(py, concat!(
                "type into the currently focused area when no element is available.\n",
                "    1. Does not auto-delete; use backspace if needed.\n",
                "    2. Multi-line or long text is inserted whole, exactly as given, indentation kept. Do not use the shell or the clipboard to enter text.\n",
                "    3. Example: typewrite {\"value\": \"hi, how are you\"}",
            ))))?,
        tool("scroll", &|| Ok(display(py, &[("id", display(py, &[("type", intern!(py, "integer").as_any())])?.as_any()), ("direction", display(py, &[("type", intern!(py, "string").as_any())])?.as_any())])?), Desc::Constant(constant!(py, concat!(
                "scroll an element in a direction (`up/down/left/right`).\n",
                "    1. Example: scroll {\"id\": 9, \"direction\": \"up\"}",
            ))))?,
        tool("hotkey", &|| Ok(display(py, &[("value", display(py, &[("type", intern!(py, "string").as_any())])?.as_any())])?), Desc::Constant(constant!(py, concat!(
                "OS hotkeys (max 3 keys pairs). Applies to `<Front_screen>`.\n",
                "    1. Use only for OS-level shortcut combinations (e.g., `ctrl+c`, `ctrl+q`, `super+down`).\n",
                "    2. Examples:\n",
                "        1. hotkey {\"value\": \"enter\"}\n",
                "        2. hotkey {\"value\": \"ctrl+shift+s\"}",
            ))))?,
        tool("screenshot", &|| Ok(display(py, &[("id", display(py, &[("type", intern!(py, "integer").as_any())])?.as_any())])?), Desc::Constant(constant!(py, concat!(
                "Capture a UI element part as an image and copy it to the clipboard for pasting elsewhere.\n",
                "    1. It takes a screenshot without annotation, so do not trigger it to capture the magenta element number.\n",
                "    2. Image is ready to paste with ctrl+v.\n",
                "    3. Example: screenshot {\"id\": 15}",
            ))))?,
        tool("ground_click", &|| Ok(display(py, &[("x", display(py, &[("type", intern!(py, "integer").as_any())])?.as_any()), ("y", display(py, &[("type", intern!(py, "integer").as_any())])?.as_any()), ("button", display(py, &[("type", intern!(py, "string").as_any()), ("enum", PyList::new(py, [intern!(py, "left"), intern!(py, "right")])?.as_any())])?.as_any()), ("clicks", display(py, &[("type", intern!(py, "integer").as_any())])?.as_any())])?), Desc::Constant(constant!(py, concat!(
                "Click at a point of the screenshot, by coordinates. Only for a target that has NO [id].\n",
                "    1. An element comes first: when the target has an [id], use left_click or right_click. An [id] is exact, a point is read by eye. Use this only when you see the target in the image and it has no [id] (a canvas, a map, a drawing, a game board), or when its [id] box or its name in <element_tree> does not match what the image shows there.\n",
                "    2. `x` and `y`: the CENTER of the target on the 0-1000 scale of the screenshot (0,0 top-left, 1000,1000 bottom-right). Never pixels.\n",
                "    3. `button`: \"left\" or \"right\". `clicks`: how many times, 1, 2 (double click) or 3 (triple click). A right click is always one.\n",
                "    4. It only clicks. To write there, use typewrite right after it, in the same step: the click puts the cursor at the point, typewrite writes. (input needs an [id].)\n",
                "    5. Check it on the next screenshot. If it landed beside the target, correct the point by how far it was off.\n",
                "    6. Examples:\n",
                "        1. ground_click {\"x\": 426, \"y\": 595, \"button\": \"left\", \"clicks\": 1}\n",
                "        2. Two in one step, a chess piece and then its new square: ground_click {\"x\": 426, \"y\": 595, \"button\": \"left\", \"clicks\": 1}, ground_click {\"x\": 426, \"y\": 512, \"button\": \"left\", \"clicks\": 1}\n",
                "        3. Write where there is no [id]: ground_click {\"x\": 300, \"y\": 420, \"button\": \"left\", \"clicks\": 1}, typewrite {\"value\": \"hi, how are you\"}",
            ))))?,
        tool("ground_drag", &|| Ok(display(py, &[("from_x", display(py, &[("type", intern!(py, "integer").as_any())])?.as_any()), ("from_y", display(py, &[("type", intern!(py, "integer").as_any())])?.as_any()), ("to_x", display(py, &[("type", intern!(py, "integer").as_any())])?.as_any()), ("to_y", display(py, &[("type", intern!(py, "integer").as_any())])?.as_any())])?), Desc::Constant(constant!(py, concat!(
                "Hold the left button down at one point of the screenshot, move to another point and release it there. Every drag is made with this, also of a thing that has an [id].\n",
                "    1. `from_x`, `from_y`: the point to hold, exactly on the thing you drag. `to_x`, `to_y`: the point to release it at. Both on the 0-1000 scale of the screenshot, as in ground_click. Never pixels.\n",
                "    2. For a straight move keep the other coordinate the same.\n",
                "    3. Check it on the next screenshot. If nothing moved, the hold was beside the thing: aim at its exact middle.\n",
                "    4. Example: ground_drag {\"from_x\": 259, \"from_y\": 595, \"to_x\": 259, \"to_y\": 480} (a chess piece, two squares up)",
            ))))?,

        // -- <task_completion> (the only place `done` is documented) -----------
        tool("done", &|| Ok(display(py, &[("value", display(py, &[("type", intern!(py, "string").as_any())])?.as_any())])?), Desc::Constant(constant!(py, concat!(
                "Use `done` as a dedicated final step only, after reviewing <agent_history> to confirm every requested task is finished and doing a final visual verification from the latest image.\n",
                "    1. Step 1 (no `done`): finish/cleanup + update ToDos/scratchpad.\n",
                "    2. Step 2: output ONLY Format: done {\"value\": \"<end-to-end summary in markdown format>\"}\n",
                "    3. Write `value` in Markdown - headings, `-` bullets, `**bold**`, backticks and fenced code blocks as the summary needs them.\n",
                "    4. Never combine `done` with any other action/tool in the same step.\n",
                "    5. While scan is off there is no image: base the final verification on the latest tool results.",
            ))))?,
    ])?;
    live_tools.call1((notes.add(actions)?,))
}

/// A tool's description: a constant of _main_tools, or the scan tool's
/// f-string around ", ".join(SCREEN_TOOLS).
enum Desc<'a, 'py> {
    Constant(&'a Bound<'py, PyString>),
    ScreenTools(&'static str, &'static str),
}

/// Claude's `agent_memory` notes tool. `final` is the agent's closing tool (always
/// the only call of its turn); `work` names its action calls.
///
/// `batched` (every agent): the opening sentences say the call never ends a
/// turn. Claude treats a notes tool as a think step - it calls it, ends the
/// turn to wait for the result and acts on the next turn - unless told the
/// actions belong in the SAME message. Measured 2026-10-05 on the driver's
/// step 1 (Sonnet 5): notes+action in one turn 0/5 before, 5/6 with this
/// wording plus the matching <blocks> rule in claude_prompt.md and the per-turn
/// reminder the driver appends to its live message. Keep the name: a renamed
/// tool (`step_notes`) was refused by Sonnet 5.5 / Opus 5 as reasoning
/// extraction.
#[pyfunction]
#[pyo3(
    pass_module,
    name = "_claude_reasoning_tool",
    signature = (r#final, work = Given::Missing, batched = Given::Missing),
    text_signature = "(final, work='calls', batched=False)"
)]
fn claude_reasoning_tool<'py>(
    m: &Bound<'py, PyModule>,
    r#final: Bound<'py, PyAny>,
    work: Given<'py>,
    batched: Given<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    let py = m.py();
    let work = match work {
        Given::Value(work) => work,
        Given::Missing => intern!(py, "calls").clone().into_any(),
    };
    // if batched: (the default, False, is false with nothing to ask)
    let batched = match batched {
        Given::Value(batched) => batched.is_truthy()?,
        Given::Missing => false,
    };
    let opening = if batched {
        fstring(py, &[
            &text(py, concat!(
                "Your written notes for this step: a log entry, not an action. It has no result and nothing waits on ",
                "it, so it NEVER ends a turn: emit it first in the list and the ",
            )),
            &work,
            &text(py, concat!(
                " that do this step's \"Doing\" ",
                "in the SAME message. A message holding only this call and no action is a wasted turn. The call is ",
                "replayed in <agent_history>, so your future self can read what you knew and decided at every step.\n",
            )),
        ])?
    } else {
        fstring(py, &[
            &text(py, "Your notes to yourself for this step. Call it FIRST in every step, then the "),
            &work,
            &text(py, concat!(
                " that do the work, ",
                "all in the same turn. The harness does nothing with it (its result is just `ok`), but the call is ",
                "replayed in <agent_history>, so your future self can read what you knew and decided at every step.\n",
            )),
        ])?
    };
    let make = name(m, "_tool")?;
    let fields = name(m, "CLAUDE_REASONING_FIELDS")?;
    let rules = fstring(py, &[
        &text(py, concat!(
            "- `memory` and `next_goal` are filled every step: `memory` follows <memory>, `next_goal` follows <next_goal>.\n",
            "- Not used on the `",
        )),
        &r#final,
        &text(py, "` step: `"),
        &r#final,
        &text(py, concat!(
            "` is always the only call of its turn.\n",
            "- Format: agent_memory {\"memory\": \"...\", \"next_goal\": \"...\"}",
        )),
    ])?;
    make.call1((intern!(py, "agent_memory"), fields, opening.add(rules)?))
}

/// Runs the lines of service.py after its import line, in their order, and
/// binds what each one makes on the module. The loader calls it once, right
/// after it binds the imported names, and then deletes it.
#[pyfunction]
#[pyo3(pass_module, name = "_build")]
fn build<'py>(m: &Bound<'py, PyModule>) -> PyResult<()> {
    let py = m.py();
    // service.py's two functions come from its def statements further down,
    // so until then its module does not have them. register() gave this
    // module its own, and those are taken out here: each def below binds a
    // new one where service.py bound it.
    let globals = m.dict();
    for key in [intern!(py, "as_jpeg_base64"), intern!(py, "_main_tools"), intern!(py, "_claude_reasoning_tool")] {
        if globals.contains(key)? {
            globals.del_item(key)?;
        }
    }

    // The annotated screenshot goes to the model as JPEG on every platform: the
    // macOS scanner encodes it that way (its tree/element.py, LLM_IMAGE_FORMAT),
    // the web agent too, and every provider request builder in AutoCua/llm_provider
    // labels the image "image/jpeg" - one format the whole stack has proven
    // against every provider. The Linux scanner keeps its lossless PNG for the
    // frontend preview and the debug dumps; this is the ONE place, on the way to
    // the model (LLMManager.send_request below), where that PNG becomes the same JPEG
    // the other platforms send. The request builders stay identical to macOS.
    //
    // Quality 85 with no chroma subsampling (4:4:4) are the macOS scanner's own
    // settings: full-resolution chroma is what keeps the thin magenta index
    // labels crisp - PIL's default 4:2:0 smears them. Input that is already JPEG
    // passes through untouched, so a scanner that emits JPEG costs nothing here.
    store(m, "JPEG_QUALITY", &85i32.into_pyobject(py)?.into_any())?;
    store(m, "JPEG_SUBSAMPLING", &0i32.into_pyobject(py)?.into_any())?;

    // def as_jpeg_base64(image_base64):
    define(m, "as_jpeg_base64", wrap_pyfunction!(as_jpeg_base64, m)?)?;

    // ---------------------------------------------------------------------------
    // NATIVE TOOLS: the main driver calls these tools natively; no JSON envelope.
    // The provider returns structured calls, tool_calls_to_steps() converts them
    // into the same `[{type, ...}]` action dicts route_action already consumes,
    // and the controller is untouched.
    //
    // In quality mode a `reasoning` tool carries the step's notes (thinking,
    // memory, next_goal) and every action tool carries only its own fields.
    // In fast mode a `memory` tool carries them as one text (see
    // MAIN_NOTES_FIELDS_FAST).
    // tool_choice is forced (required / {"type": "any"} / mode="ANY"), so a
    // text-only step is unrepresentable; the text channel remains for free
    // prose only.
    // ---------------------------------------------------------------------------

    // Fast mode's notes tool is `memory`, one text in three labeled parts: what
    // the last step's calls really did, what to carry on from this screen, and
    // the next goal (<memory> in fast_system_prompt.md).
    let fields = display(py, &[("memory", note_field(py, "Follow <memory>, all three parts, every step: \"Did: <last batch> - <worked | failed at <call> | unclear>, <what the screen shows>. Need later: <facts this screen will not be there to give, exactly as shown | none>. Next goal: <first ..., then ..., then ...>. If <visible change> → <next move | think: <decision>>.\"")?.as_any())])?;
    store(m, "MAIN_NOTES_FIELDS_FAST", &fields)?;

    // The MAIN DRIVER's `reasoning` tool fields (quality mode; fast mode's are
    // above): the coder's design in screen terms. The verdict is judged on the CURRENT
    // screenshot, targets are named by name/role in `next_goal` and locked to
    // fresh [id]s in `memory`'s Targets line every step, and the guard is the
    // visible change the next screenshot must show. No S<n> codes, no "not
    // required": a route step omits `thinking` and the snapshot shows "skipped".
    let fields = display(py, &[
        ("thinking", note_field(py, "Your reasoning, written for your future self, not for the user. Not every step: think in bursts. Follow <thinking>: \"JUDGE: ... UNDERSTAND: ... DECIDE: ... ROUTE: 1. ... 2. ... 3. ...\" (FULL) when there is no route, it is used up, or a new surface appeared; a short freeform paragraph (RECOVERY) after a guard failed on the screenshot; 1-3 judgment lines (BRIEF) on a surprise that leaves the route standing. Omit it (or pass \"\") on a route step: the previous \"Next:\" named this action, its visible-change guard holds on the current screenshot, and every named target resolves to exactly one [id].")?.as_any()),
        ("memory", note_field(py, "Follow <memory>. Open with the verdict on the previous step, judged on the CURRENT screenshot, never on what a tool result claims: \"Last step worked: <what the screen shows>\", \"Last step failed: <what the screen shows instead>\" or \"Last step unclear: <what is ambiguous, and what would settle it>\". First step: \"Task start.\" Then the key context (app/screen state; a tool used, its purpose and important result) and, on any step that touches UI, the Targets line: \"Targets: id N (name/type/valuePattern.value/active), ...\" resolved from the CURRENT <element_tree> before acting. 2-4 tight lines.")?.as_any()),
        ("next_goal", note_field(py, "Follow <next_goal>: \"Doing: <this step> (ToDo: <task_name>). If <visible change the next screenshot must show> → Next: <action on a target named by NAME/ROLE | think: <decision to make>>.\" Never name a successor target by [id]: ids are re-assigned every scan. On a route step, \"Doing\" is the next line of the ROUTE and \"Next:\" the line after it.")?.as_any()),
    ])?;
    store(m, "MAIN_REASONING_FIELDS", &fields)?;

    // MAIN_REASONING_TOOL = _tool("reasoning", MAIN_REASONING_FIELDS, r"""...""",
    //                             optional=REASONING_OPTIONAL)
    let make = name(m, "_tool")?;
    let fields = name(m, "MAIN_REASONING_FIELDS")?;
    let optional = name(m, "REASONING_OPTIONAL")?;
    let description = PyString::new(py, concat!(
        "Your notes to yourself for this step. Call it FIRST in every step, then the calls that do the work, all in the same turn. The harness does nothing with it (its result is just `ok`), but the call is replayed in <agent_history>, so your future self can read the reasoning behind every step.\n",
        "- `memory` and `next_goal` are filled every step. `thinking` is not: you think in bursts (see <thinking>). A FULL thinking ends with a ROUTE of the next 2-5 steps, each an action on a target named by NAME/ROLE with its visible-change guard; on each step of that route omit `thinking` (or pass \"\"), and think again only when the route is used up, a guard fails on the screenshot, a new surface appears, or the route said \"think\". A screenshot that shows exactly what the guard predicted is confirmation, not new information: it goes into `memory`, never into a new thinking or a new ROUTE.\n",
        "- Every step, thinking or not, resolves the route's named targets to fresh [id]s from the CURRENT <element_tree> and locks them in `memory`'s Targets line before acting. A target that resolves to 0 or 2+ ids, or is only partially visible, means this step thinks.\n",
        "- A step may be `reasoning` alone when you need to think before you act (it costs a fresh screen scan); the next step then does the work. Do not chain several such steps.\n",
        "- Not used on the `done` step: `done` is always the only call of its turn.\n",
        "- Format: reasoning {\"thinking\": \"\", \"memory\": \"...\", \"next_goal\": \"...\"}\n",
        "- Examples:\n",
        "  1. Route step (no thinking; \"Doing\" is the next route line):\n",
        "     reasoning {\"memory\": \"Last step worked: Mail front, the message list showing as predicted. Targets: id 31 (name='Search', type='TextField', active='True').\", \"next_goal\": \"Doing: search Mail for the invoice (ToDo: Find the invoice). If the message list shows only messages matching 'invoice' → Next: think: pick the message to open.\"}\n",
        "  2. New surface (FULL thinking, ends with the ROUTE):\n",
        "     reasoning {\"thinking\": \"JUDGE: PASS, the Gmail compose window is open as predicted, To field empty. UNDERSTAND: known: To, Subject and body are in the tree as text fields; assumed: focus is in To, the tree does not say. DECIDE: fill the three fields in one batch and guard on the body showing the text, since a wrong focus would drop the typing into the wrong field; Send is the next surface change, so the route stops after it. ROUTE: 1. input To, Subject and body in one batch, if the body shows the flight text. 2. click Send, if the compose window closes and 'Message sent' appears → think: verify the sent mail, then mark the ToDo.\", \"memory\": \"Last step worked: compose window open, guard held. Targets: id 12 (name='To', type='TextField'), id 14 (name='Subject', type='TextField'), id 20 (name='Message Body', type='TextArea').\", \"next_goal\": \"Doing: fill To, Subject and body (ToDo: Send flight email). If the body shows the flight text → Next: click the Send button.\"}\n",
        "  3. Recovery after a failed guard:\n",
        "     reasoning {\"thinking\": \"Failed: the To field is still empty after input on id 74; the screenshot shows the cursor in the Subject field. Wrong belief: that compose focuses To on open; it focused Subject. Narrowest fix: click the To field first, then input. Guard: the To field shows the address. Route holds after this.\", \"memory\": \"Last step failed: To field empty, focus was in Subject. Correction carried: click a field before typing into it in this compose window. Targets: id 74 (name='To', type='TextField').\", \"next_goal\": \"Doing: click the To field and input abc@gmail.com (ToDo: Send flight email). If the To field shows abc@gmail.com → Next: input the subject.\"}",
    ));
    let made = make.call((intern!(py, "reasoning"), fields, description), Some(&keyword(py, "optional", optional)?))?;
    store(m, "MAIN_REASONING_TOOL", &made)?;

    // MAIN_NOTES_TOOL_FAST = _tool("memory", MAIN_NOTES_FIELDS_FAST, r"""...""")
    let make = name(m, "_tool")?;
    let fields = name(m, "MAIN_NOTES_FIELDS_FAST")?;
    let description = PyString::new(py, concat!(
        "Your one note for this step, and your context for the next one: the screen is replaced and your thinking is not kept, so what this note leaves out is lost. It is a log entry, not an action: it has no result and nothing waits on it, so it NEVER ends a turn. Emit it FIRST, and in the SAME turn the batch that does its \"Next goal\". A turn holding only this call is wasted.\n",
        "- One text, three parts, all of them every step, in this order (see <memory>):\n",
        "  1. \"Did:\" what the last batch did, judged on its results and the CURRENT screenshot: worked, failed at <call> (nothing after it was executed) or unclear (still loading), and what the screen shows. For work the screen does not show (`web`, `shell`, a sub-agent's report): what the result brought. First step: \"task start\".\n",
        "  2. \"Need later:\" the facts a later step needs and this screen will not be there to give, exactly as shown: a value, a path, the state you leave behind, what was ruled out and why. Only what is new; \"none\" when nothing is.\n",
        "  3. \"Next goal:\" the batch you send in this turn, told as the sequence it runs in - first, then, then - with targets by NAME/ROLE (an [id] is new on every scan). \"If ...\" is the visible change that proves the whole batch; behind the \"→\" goes the move after it, or \"think: <what to decide>\".\n",
        "- Results only, never the reasoning behind them, and no longer than the facts need.\n",
        "- Not used on the `done` step: `done` is always the only call of its turn.\n",
        "- Format: memory {\"memory\": \"Did: <last batch> - <worked | failed at <call> | unclear>, <what the screen shows>. Need later: <facts | none>. Next goal: <first ..., then ..., then ...>. If <visible change> → <next move | think: <decision>>.\"}\n",
        "- Examples:\n",
        "  1. memory {\"memory\": \"Did: opened the invoice mail - worked, Thunderbird shows it in full. Need later: Northwind, invoice 4471, $1,280.00, due 14 March. Next goal: bring the file 'Invoices' in LibreOffice Calc to the front. If its table shows → type the four values into the first empty row.\"}\n",
        "  2. memory {\"memory\": \"Did: clicked the Downloads folder - failed at that click, Files is still on Home. Need later: a single click on a folder only selects it, the item that opens it on one click sits in the sidebar. Next goal: click Downloads in the sidebar. If Files lists the contents of Downloads → open abc.pdf in the file list.\"}",
    ));
    let made = make.call1((intern!(py, "memory"), fields, description))?;
    store(m, "MAIN_NOTES_TOOL_FAST", &made)?;

    // The tools that act on the screen. While the main driver's scan is off
    // (the `scan` tool) they are taken out of the tool list sent to the model and
    // out of the names it may call, and they come back with scan on.
    let screen_tools = PyTuple::new(py, [intern!(py, "left_click"), intern!(py, "right_click"), intern!(py, "input"), intern!(py, "typewrite"), intern!(py, "scroll"), intern!(py, "hotkey"), intern!(py, "screenshot"), intern!(py, "ground_click"), intern!(py, "ground_drag")])?;
    store(m, "SCREEN_TOOLS", screen_tools.as_any())?;

    // The tools of an Agent screen run alone: in a run on your own screen the
    // main driver takes them out of the tool list sent to the model and out of
    // the names it may call (computer/service.rs). switch_app is one: on your
    // own screen the desktop lets no program bring another app's window
    // forward (controller/tool/switch_app.rs). So it is not among SCREEN_TOOLS
    // above either: the scan tool's text names those, and that text is the
    // same in a run on your own screen. push_screen and ask_user are the two
    // that reach the user, as on Windows: the Agent screen handed to them for
    // one thing they do there themselves, and a question they answer in the
    // app (controller/view.py).
    store(m, "AGENT_SCREEN_TOOLS", PyTuple::new(py, [intern!(py, "switch_app"), intern!(py, "push_screen"), intern!(py, "ask_user")])?.as_any())?;

    // def _main_tools(track: dict, notes: dict = None) -> list:
    define(m, "_main_tools", wrap_pyfunction!(main_tools, m)?)?;

    // MAIN_TOOLS = _main_tools({}, notes=MAIN_REASONING_TOOL)
    // MAIN_TOOLS_FAST = _main_tools({}, notes=MAIN_NOTES_TOOL_FAST)
    for (key, notes) in [("MAIN_TOOLS", "MAIN_REASONING_TOOL"), ("MAIN_TOOLS_FAST", "MAIN_NOTES_TOOL_FAST")] {
        let make = name(m, "_main_tools")?;
        let track = PyDict::new(py);
        let made = make.call((track,), Some(&keyword(py, "notes", name(m, notes)?)?))?;
        store(m, key, &made)?;
    }

    // Per-action defaults for the main driver - guarantees route_action always
    // receives every field of an action, even one the model left out.
    let empty = PyString::new(py, "").into_any();
    let zero = 0i32.into_pyobject(py)?.into_any();
    let one = 1i32.into_pyobject(py)?.into_any();
    // A point the model left out stays None, so the tool refuses it in words
    // and never clicks at 0,0.
    let none = py.None().into_bound(py);
    let defaults = display(py, &[
        ("reasoning", display(py, &[("thinking", &empty), ("memory", &empty), ("next_goal", &empty)])?.as_any()),
        ("left_click", display(py, &[("id", &zero), ("clicks", &one)])?.as_any()),
        ("right_click", display(py, &[("id", &zero)])?.as_any()),
        ("screenshot", display(py, &[("id", &zero)])?.as_any()),
        ("ground_click", display(py, &[("x", &none), ("y", &none), ("button", intern!(py, "left").as_any()), ("clicks", &one)])?.as_any()),
        ("ground_drag", display(py, &[("from_x", &none), ("from_y", &none), ("to_x", &none), ("to_y", &none)])?.as_any()),
        ("input", display(py, &[("id", &zero), ("value", &empty)])?.as_any()),
        ("typewrite", display(py, &[("value", &empty)])?.as_any()),
        ("scroll", display(py, &[("id", &zero), ("direction", intern!(py, "down").as_any())])?.as_any()),
        ("hotkey", display(py, &[("value", &empty)])?.as_any()),
        ("switch_app", display(py, &[("id", &zero)])?.as_any()),
        ("push_screen", display(py, &[("value", &empty)])?.as_any()),
        ("ask_user", display(py, &[("value", &empty)])?.as_any()),
        ("wait", display(py, &[("value", &empty)])?.as_any()),
        ("scan", display(py, &[("value", &empty)])?.as_any()),
        ("web", display(py, &[("value", &empty)])?.as_any()),
        ("shell", display(py, &[("value", &empty)])?.as_any()),
        ("sub_agent", display(py, &[("agent_type", intern!(py, "coder_agent").as_any()), ("value", &empty)])?.as_any()),
        ("agent_wait", display(py, &[("agent_type", intern!(py, "coder_agent").as_any()), ("agent_id", &zero), ("value", &empty)])?.as_any()),
        ("todo_list", display(py, &[("value", &empty)])?.as_any()),
        ("update_todo", display(py, &[("value", &empty)])?.as_any()),
        ("rewrite_todo", display(py, &[("line", &empty), ("value", &empty), ("reason", &empty)])?.as_any()),
        ("scratchpad", display(py, &[("value", &empty)])?.as_any()),
        ("skills", display(py, &[("action", &empty), ("id", &zero)])?.as_any()),
        ("done", display(py, &[("value", &empty)])?.as_any()),
    ])?;
    store(m, "MAIN_ACTION_DEFAULTS", &defaults)?;

    // Fast mode: the same map with `memory` in place of `reasoning`.
    // tool_calls_to_steps reads it to find the mode's notes tool.
    let fast = display(py, &[("memory", display(py, &[("memory", &empty)])?.as_any())])?;
    fast.update(without_reasoning(m)?.as_mapping())?;
    store(m, "MAIN_ACTION_DEFAULTS_FAST", &fast)?;

    store(m, "MAIN_TOOL_NAMES", &name_set(m, "MAIN_TOOLS")?)?;
    store(m, "MAIN_TOOL_NAMES_FAST", &name_set(m, "MAIN_TOOLS_FAST")?)?;

    // ---------------------------------------------------------------------------
    // CLAUDE: any Claude model, whatever the provider (anthropic direct, or a Claude
    // entry on OpenRouter; see LLMManager.claude). Every agent runs on
    // its own claude_prompt.md (the main driver in quality mode only) with its own
    // notes tool, `agent_memory`: `memory` and `next_goal`, both filled every step.
    // The Claude prompts have no <assessment> block and no thinking field, so
    // both fields are required (no REASONING_OPTIONAL here).
    // ---------------------------------------------------------------------------
    let fields = display(py, &[
        ("memory", note_field(py, "Follow <memory>. Filled every step.")?.as_any()),
        ("next_goal", note_field(py, "Follow <next_goal>. Filled every step.")?.as_any()),
    ])?;
    store(m, "CLAUDE_REASONING_FIELDS", &fields)?;

    // def _claude_reasoning_tool(final: str, work: str = "calls", batched: bool = False) -> dict:
    define(m, "_claude_reasoning_tool", wrap_pyfunction!(claude_reasoning_tool, m)?)?;

    store(m, "_CLAUDE_REASONING_DEFAULTS", display(py, &[("memory", &empty), ("next_goal", &empty)])?.as_any())?;

    // MAIN_TOOLS_CLAUDE = _main_tools({}, notes=_claude_reasoning_tool("done", batched=True))
    let make = name(m, "_main_tools")?;
    let track = PyDict::new(py);
    let claude = name(m, "_claude_reasoning_tool")?;
    let notes = claude.call((intern!(py, "done"),), Some(&keyword(py, "batched", true)?))?;
    let made = make.call((track,), Some(&keyword(py, "notes", notes)?))?;
    store(m, "MAIN_TOOLS_CLAUDE", &made)?;

    // MAIN_ACTION_DEFAULTS_CLAUDE = {"agent_memory": dict(_CLAUDE_REASONING_DEFAULTS),
    //                                **{k: v for k, v in MAIN_ACTION_DEFAULTS.items() if k != "reasoning"}}
    let copy = name(m, "dict")?;
    let claude_defaults = name(m, "_CLAUDE_REASONING_DEFAULTS")?;
    let claude = display(py, &[("agent_memory", &copy.call1((claude_defaults,))?)])?;
    claude.update(without_reasoning(m)?.as_mapping())?;
    store(m, "MAIN_ACTION_DEFAULTS_CLAUDE", &claude)?;
    store(m, "MAIN_TOOL_NAMES_CLAUDE", &name_set(m, "MAIN_TOOLS_CLAUDE")?)?;

    // class LLMManager(_LLMManager):
    //     """The shared LLMManager with this platform's tool lists."""
    //     MAIN_TOOLS = MAIN_TOOLS
    //     MAIN_TOOLS_FAST = MAIN_TOOLS_FAST
    //     MAIN_TOOLS_CLAUDE = MAIN_TOOLS_CLAUDE
    //     SCREEN_TOOLS = SCREEN_TOOLS
    //
    //     def send_request(self, messages, annotated_screenshot_base64=None): ...
    let class = class_statement(m)?;
    store(m, "LLMManager", &class)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Its part of the module
// ---------------------------------------------------------------------------

/// Fills the module that takes service.py's place with what never changes:
/// the docstring, _main_tools, _claude_reasoning_tool and as_jpeg_base64, and _build, which
/// the loader calls once it has bound the import line's names (see the top
/// of this file).
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.setattr("__doc__", MODULE_DOC)?;
    m.add_function(wrap_pyfunction!(main_tools, m)?)?;
    m.add_function(wrap_pyfunction!(claude_reasoning_tool, m)?)?;
    m.add_function(wrap_pyfunction!(as_jpeg_base64, m)?)?;
    m.add_function(wrap_pyfunction!(build, m)?)?;
    Ok(())
}
