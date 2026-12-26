//! view: the Claude models' table (MODEL_MAPPINGS) and the request fields
//! each model takes: the sampling knobs, adaptive thinking with its effort,
//! and tool_choice.
//!
//! The Rust copy of llm_provider/anthropic/view.py. Python imports it under
//! its old dotted name, AutoCua.llm_provider.anthropic.view
//! (llm_provider/anthropic/__init__.py points that name here), and finds the
//! same names in the same order, with the same values and return values.
//!
//! view.py did its work when it was imported; here that is two steps.
//! register() gives the module _build. Then the loader binds what view.py's
//! import line bound (entry_value) and calls _build(), which runs the rest of
//! view.py's lines in their order: the three tables, then each function where
//! its def was.
//!
//! Every global a line reads (MODEL_MAPPINGS, SAMPLING_PARAMS,
//! ADAPTIVE_THINKING, entry_value, dict) is read from this module at that
//! moment, as Python reads a global, so a caller or a test that replaces or
//! changes one is obeyed.

use pyo3::exceptions::PyTypeError;
use pyo3::prelude::*;
use pyo3::pyclass::CompareOp;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyBool, PyDict, PyIterator, PyString, PyTuple};

use crate::ios::controller;

type Obj<'py> = Bound<'py, PyAny>;

// ---------------------------------------------------------------------------
// The table
// ---------------------------------------------------------------------------

/// One value in a model's entry: a str (Text), a bool (Flag) or a whole
/// number (Number).
#[derive(Clone, Copy)]
enum Value {
    Text(&'static str),
    Flag(bool),
    Number(i64),
}

use Value::{Flag, Number, Text};

// Model mappings for Anthropic provider
// Maps user-friendly names to actual API model names
//
// max_tokens: how long one answer may be, its thinking included, for every
// agent and the coder. The models' own maximum.
//
// One block per model, in the table's order, and in each block the entry's
// keys in their order. To add a Claude model, copy a block and change its
// values: Text("..."), Flag(true) / Flag(false), Number(16000). The app
// rebuilds this file by itself on its next start.
const MODEL_MAPPINGS: &[(&str, &[(&str, Value)])] = &[
    // The same settings for all three. Adaptive thinking with an effort; the
    // sampling knobs (temperature, top_p, top_k) are a 400. tool_choice is
    // "auto": Opus 5.6 and Sonnet 5.6 refuse a forced call (a 400), and
    // Haiku 5.5 takes one but then never thinks. The loop's no-tool-called
    // nudge covers a turn that comes back without a call.
    ("claude-opus-5.6", &[
        ("api_name", Text("claude-opus-5-6")),
        ("vision", Flag(true)),
        ("display_name", Text("Claude Opus 5.6")),
        ("max_tokens", Number(128000)),
        ("sampling", Flag(false)),
        ("effort", Text("low")),
        ("coder_effort", Text("medium")),
        ("tool_choice", Text("auto")),
    ]),
    ("claude-sonnet-5.6", &[
        ("api_name", Text("claude-sonnet-5-6")),
        ("vision", Flag(true)),
        ("display_name", Text("Claude Sonnet 5.6")),
        ("max_tokens", Number(128000)),
        ("sampling", Flag(false)),
        ("effort", Text("low")),
        ("coder_effort", Text("medium")),
        ("tool_choice", Text("auto")),
    ]),
    ("claude-haiku-5.5", &[
        ("api_name", Text("claude-haiku-5-5")),
        ("vision", Flag(true)),
        ("display_name", Text("Claude Haiku 5.5")),
        ("max_tokens", Number(128000)),
        ("sampling", Flag(false)),
        ("effort", Text("low")),
        ("coder_effort", Text("medium")),
        ("tool_choice", Text("auto")),
    ]),
    // Opus 5.5 in fast mode: the same model, writing its answer up to 2.5
    // times as fast, at twice the price ($8 / $40 a million tokens). `speed`
    // goes into the request as it stands here (service.rs). Opus 5.6 has no
    // fast mode on Anthropic's own API. The other settings are those of the
    // three above: thinking cannot be turned off and a forced call is a 400.
    ("claude-opus-5.5-fast", &[
        ("api_name", Text("claude-opus-5-5")),
        ("vision", Flag(true)),
        ("display_name", Text("Claude Opus 5.5 Fast")),
        ("max_tokens", Number(128000)),
        ("sampling", Flag(false)),
        ("effort", Text("low")),
        ("coder_effort", Text("medium")),
        ("tool_choice", Text("auto")),
        ("speed", Text("fast")),
    ]),
];

/// MODEL_MAPPINGS as the dict view.py made: one dict per model, keys in the
/// table's order.
fn model_mappings(py: Python<'_>) -> PyResult<Bound<'_, PyDict>> {
    let table = PyDict::new(py);
    for (model, fields) in MODEL_MAPPINGS {
        let entry = PyDict::new(py);
        for (key, value) in *fields {
            let key = PyString::intern(py, key);
            match value {
                Text(text) => entry.set_item(key, PyString::new(py, text))?,
                Flag(flag) => entry.set_item(key, PyBool::new(py, *flag))?,
                Number(number) => entry.set_item(key, *number)?,
            }
        }
        table.set_item(PyString::new(py, model), entry)?;
    }
    Ok(table)
}

// ---------------------------------------------------------------------------
// Python's statements (the shared ones in lib.rs's ios::controller, given
// this module)
// ---------------------------------------------------------------------------

/// This module, as registered: its globals are read from it at run time.
static MODULE: PyOnceLock<Py<PyModule>> = PyOnceLock::new();

fn module(py: Python<'_>) -> PyResult<Bound<'_, PyModule>> {
    MODULE
        .get_or_try_init(py, || py.import(format!("{}.anthropic.view", super::super::NATIVE)).map(Bound::unbind))
        .map(|m| m.bind(py).clone())
}

/// One of this module's globals (or a builtin), read now, as Python reads a
/// global name. A missing one is Python's NameError, naming the name.
fn g<'py>(py: Python<'py>, wanted: &str) -> PyResult<Obj<'py>> {
    controller::name(&module(py)?, wanted)
}

/// `value.get(key)`, the method looked up when it is called.
fn get<'py>(value: &Obj<'py>, key: &str) -> PyResult<Obj<'py>> {
    value.call_method1("get", (key,))
}

/// `for info in MODEL_MAPPINGS.values():`, the global read now.
fn entries(py: Python<'_>) -> PyResult<Bound<'_, PyIterator>> {
    g(py, "MODEL_MAPPINGS")?.call_method0("values")?.try_iter()
}

/// `info["api_name"] == api_name and info.get(<key>)`, as an `if` takes it.
fn matches(info: &Obj<'_>, api_name: &Obj<'_>, key: &str) -> PyResult<bool> {
    Ok(info.get_item("api_name")?.rich_compare(api_name, CompareOp::Eq)?.is_truthy()? && get(info, key)?.is_truthy()?)
}

/// A def's parameters bound to a call's arguments, as Python binds them:
/// the positional ones first, then the keywords; each slot is the argument
/// given, or None where the def's default applies. `selfs` is 1 for a
/// method, whose self Python counts in its messages. service.rs binds its
/// methods' arguments with it too.
pub(super) fn bind<'py>(
    function: &str,
    selfs: usize,
    args: &Bound<'py, PyTuple>,
    kwargs: Option<&Bound<'py, PyDict>>,
    params: &[&str],
    required: usize,
) -> PyResult<Vec<Option<Obj<'py>>>> {
    let most = params.len();
    let given = args.len();
    if given > most {
        let message = if required == most {
            format!(
                "{function}() takes {} positional argument{} but {} {} given",
                most + selfs,
                if most + selfs == 1 { "" } else { "s" },
                given + selfs,
                if given + selfs == 1 { "was" } else { "were" }
            )
        } else {
            format!(
                "{function}() takes from {} to {} positional arguments but {} were given",
                required + selfs,
                most + selfs,
                given + selfs
            )
        };
        return Err(PyTypeError::new_err(message));
    }
    let mut slots: Vec<Option<Obj<'py>>> = vec![None; most];
    for (slot, value) in slots.iter_mut().zip(args.iter()) {
        *slot = Some(value);
    }
    if let Some(kwargs) = kwargs {
        for (keyword, value) in kwargs.iter() {
            let keyword = keyword.str()?.to_string();
            match params.iter().position(|param| *param == keyword) {
                Some(at) if slots[at].is_some() => {
                    return Err(PyTypeError::new_err(format!(
                        "{function}() got multiple values for argument '{keyword}'"
                    )));
                }
                Some(at) => slots[at] = Some(value),
                None => {
                    return Err(PyTypeError::new_err(format!(
                        "{function}() got an unexpected keyword argument '{keyword}'"
                    )));
                }
            }
        }
    }
    let missing: Vec<String> = params[..required]
        .iter()
        .zip(&slots)
        .filter(|(_, slot)| slot.is_none())
        .map(|(param, _)| format!("'{param}'"))
        .collect();
    if !missing.is_empty() {
        let listed = match missing.len() {
            1 => missing[0].clone(),
            2 => format!("{} and {}", missing[0], missing[1]),
            n => format!("{}, and {}", missing[..n - 1].join(", "), missing[n - 1]),
        };
        return Err(PyTypeError::new_err(format!(
            "{function}() missing {} required positional argument{}: {listed}",
            missing.len(),
            if missing.len() == 1 { "" } else { "s" }
        )));
    }
    Ok(slots)
}

// ---------------------------------------------------------------------------
// The functions
// ---------------------------------------------------------------------------

#[pyfunction]
#[doc = "Get full model information from short name"]
fn get_model_info<'py>(short_name: Obj<'py>) -> PyResult<Obj<'py>> {
    let py = short_name.py();
    if g(py, "MODEL_MAPPINGS")?.contains(&short_name)? {
        return g(py, "MODEL_MAPPINGS")?.get_item(&short_name);
    }
    // If not found, assume it's already a full model name
    let info = PyDict::new(py);
    info.set_item(PyString::intern(py, "api_name"), &short_name)?;
    info.set_item(PyString::intern(py, "vision"), true)?;
    info.set_item(PyString::intern(py, "display_name"), &short_name)?;
    Ok(info.into_any())
}

#[pyfunction]
#[doc = "Sampling knobs for the model send_request is about to call.\n\
\n\
Keyed by api_name \u{2014} what the service actually receives \u{2014} NOT the short\n\
name; the two differ. Anything not marked sampling-capable returns {}\n\
(today every entry), so neither a table model nor a hand-typed name can\n\
be handed a parameter it would reject.\n"]
fn get_sampling_params<'py>(api_name: Obj<'py>) -> PyResult<Obj<'py>> {
    let py = api_name.py();
    for info in entries(py)? {
        if matches(&info?, &api_name, "sampling")? {
            return g(py, "dict")?.call1((g(py, "SAMPLING_PARAMS")?,));
        }
    }
    Ok(PyDict::new(py).into_any())
}

#[pyfunction]
#[pyo3(signature = (*args, **kwargs), text_signature = "(api_name, cli_agent=False)")]
#[doc = "Adaptive-thinking + effort request fields for the model being called.\n\
\n\
Keyed by api_name for the same reason as get_sampling_params: it is what\n\
send_request receives, and what the emergency fallback swaps in mid-call,\n\
so the level follows the model actually on the wire.\n\
\n\
Returns {} for anything without an `effort` entry: any hand-typed\n\
name. That is the safe direction: a model that predates\n\
adaptive thinking rejects both fields, so sending nothing leaves it on\n\
its own default instead of 400-ing every attempt of every step.\n"]
fn get_thinking_params<'py>(args: &Bound<'py, PyTuple>, kwargs: Option<&Bound<'py, PyDict>>) -> PyResult<Obj<'py>> {
    let py = args.py();
    let slots = bind("get_thinking_params", 0, args, kwargs, &["api_name", "cli_agent"], 1)?;
    let mut slots = slots.into_iter();
    let api_name = slots.next().flatten().unwrap_or_else(|| py.None().into_bound(py));
    let cli_agent = slots.next().flatten().unwrap_or_else(|| PyBool::new(py, false).to_owned().into_any());
    for info in entries(py)? {
        let info = info?;
        if matches(&info, &api_name, "effort")? {
            let effort = g(py, "entry_value")?.call1((&info, "effort", &cli_agent))?;
            // thinking.json's "off" and "on" (llm_manager.rs write_level puts
            // them in the entry): "off" turns thinking off (only Haiku 5.5
            // takes it); "on" is a fixed budget of 1,024 tokens, for a model
            // that takes no effort (none in the table today).
            if effort.eq("off")? || effort.eq("on")? {
                let thinking = PyDict::new(py);
                if effort.eq("on")? {
                    thinking.set_item(PyString::intern(py, "type"), PyString::intern(py, "enabled"))?;
                    thinking.set_item(PyString::intern(py, "budget_tokens"), 1024)?;
                } else {
                    thinking.set_item(PyString::intern(py, "type"), PyString::intern(py, "disabled"))?;
                }
                let fields = PyDict::new(py);
                fields.set_item(PyString::intern(py, "thinking"), thinking)?;
                return Ok(fields.into_any());
            }
            let thinking = g(py, "dict")?.call1((g(py, "ADAPTIVE_THINKING")?,))?;
            let config = PyDict::new(py);
            config.set_item(PyString::intern(py, "effort"), effort)?;
            let fields = PyDict::new(py);
            fields.set_item(PyString::intern(py, "thinking"), thinking)?;
            fields.set_item(PyString::intern(py, "output_config"), config)?;
            return Ok(fields.into_any());
        }
    }
    Ok(PyDict::new(py).into_any())
}

#[pyfunction]
#[doc = "tool_choice for the model being called: {\"type\": \"any\"} (every turn\n\
must call a tool) unless its entry sets `tool_choice`.\n\
\n\
Keyed by api_name like the two helpers above, so the coder's one-call\n\
fallback gets its own model's choice. Every entry says \"auto\" today;\n\
\"any\" is left for a hand-typed name.\n"]
fn get_tool_choice<'py>(api_name: Obj<'py>) -> PyResult<Obj<'py>> {
    let py = api_name.py();
    let choice = PyDict::new(py);
    for info in entries(py)? {
        let info = info?;
        if matches(&info, &api_name, "tool_choice")? {
            choice.set_item(PyString::intern(py, "type"), info.get_item("tool_choice")?)?;
            return Ok(choice.into_any());
        }
    }
    choice.set_item(PyString::intern(py, "type"), PyString::intern(py, "any"))?;
    Ok(choice.into_any())
}

// ---------------------------------------------------------------------------
// view.py's lines, run once the loader bound its import
// ---------------------------------------------------------------------------

/// `key = value` at the top of view.py: the module's own dict takes it.
fn store<'py>(m: &Bound<'py, PyModule>, key: &str, value: impl IntoPyObject<'py>) -> PyResult<()> {
    m.dict().set_item(PyString::intern(m.py(), key), value)
}

/// Runs the lines of view.py after its import line, in their order, and
/// binds what each one makes on the module. The loader calls it once, right
/// after it binds entry_value, and then deletes it.
#[pyfunction]
#[pyo3(pass_module, name = "_build")]
fn build(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = m.py();
    // Sampling knobs for a model that still accepts them: no entry does today.
    // `temperature` is never sent: the frontier models removed it (400
    // "`temperature` is deprecated for this model"), and one knob steers better
    // than two anyway. top_p does the real work — it holds generation to the
    // confident mass, which is what keeps tool-call arguments and schema JSON
    // well-formed. top_k is only a tail guard: it bites when the distribution is
    // unusually flat and otherwise never binds.
    let sampling = PyDict::new(py);
    sampling.set_item(PyString::intern(py, "top_p"), 0.5)?;
    sampling.set_item(PyString::intern(py, "top_k"), 40)?;
    store(m, "SAMPLING_PARAMS", sampling)?;

    // Thinking, for the models that take it. ADAPTIVE means Claude decides per
    // request whether to think and for how long, rather than being handed a fixed
    // token budget; it is the only mode the 5-series accepts, and the old
    // budget form (thinking={"type": "enabled", "budget_tokens": N}) is a 400
    // there. `effort` is the dial on top: how deep that thinking may go and how
    // much the model spends overall.
    //
    // Levels, cheapest to deepest: low | medium | high | xhigh | max. All three
    // models take all five and DEFAULT TO medium, so omitting effort is not
    // neutral. Each entry states its level for that reason.
    //
    // Thinking tokens count against the same output ceiling (max_tokens above)
    // as the visible answer and the tool-call JSON, so a turn that spends it
    // all on thinking loses the tool call it owed.
    //
    // The coder (cli_agent) reads each entry's coder_ fields: coder_effort (one
    // level deeper), and coder_tool_choice auto where the table would force a
    // call, since a forced tool call returns no thinking block.
    let adaptive = PyDict::new(py);
    adaptive.set_item(PyString::intern(py, "type"), PyString::intern(py, "adaptive"))?;
    store(m, "ADAPTIVE_THINKING", adaptive)?;

    // The table itself is MODEL_MAPPINGS at the top of this file.
    store(m, "MODEL_MAPPINGS", model_mappings(py)?)?;

    store(m, "get_model_info", wrap_pyfunction!(get_model_info, m)?)?;
    store(m, "get_sampling_params", wrap_pyfunction!(get_sampling_params, m)?)?;
    store(m, "get_thinking_params", wrap_pyfunction!(get_thinking_params, m)?)?;
    store(m, "get_tool_choice", wrap_pyfunction!(get_tool_choice, m)?)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Its part of the module
// ---------------------------------------------------------------------------

/// Fills the module that takes view.py's place with _build, which the loader
/// calls once it has bound the import line's name (see the top of this
/// file). view.py had no docstring, so neither has the module.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = m.py();
    m.add_function(wrap_pyfunction!(build, m)?)?;
    let _ = MODULE.set(py, m.clone().unbind());
    Ok(())
}
