//! view: the Inco models' table (MODEL_MAPPINGS) and the lookup that gives a
//! model's entry by its short name.
//!
//! Python imports it as AutoCua.llm_provider.inco.view
//! (llm_provider/inco/__init__.py points that name here).

use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict, PyString};

/// One value in a model's entry: a str (Text), a bool (Flag) or a whole
/// number (Number).
#[derive(Clone, Copy)]
enum Value {
    Text(&'static str),
    Flag(bool),
    Number(i64),
}

use Value::{Flag, Number, Text};

// Inco (https://api.inco.ai/v1) serves a few open models. A ":fast" name is
// the quick one, on Inco's own machines; the same name without it is slower and
// costs half. GET https://api.inco.ai/v1/models lists them all, with their
// prices and thinking levels, and needs no key.
//
// max_tokens: how long one answer may be, its thinking included, for every
// agent and the coder.
// effort: the thinking level every agent sends; coder_effort: the coder's.
// The run's own level (llm_provider/thinking.json) is written over both.

// One block per model, in the table's order, and in each block the entry's
// keys in their order. To add an Inco model, copy a block and change its
// values: Text("..."), Flag(true) / Flag(false) and Number(65536), and give it
// its levels in thinking.json. The app rebuilds this file by itself on its
// next start.
const MODEL_MAPPINGS: &[(&str, &[(&str, Value)])] = &[
    // DeepSeek's newest, its version of 2026-12-14. It reads images, holds
    // 1,048,576 tokens and thinks at none, low, high or max (Inco's list,
    // 2026-12-28). Inco names no maximum for an answer: 65536 is what DeepSeek
    // gives one that thinks when a request says nothing.
    ("deepseek-v4.1-flash:fast", &[
        ("api_name", Text("deepseek-v4.1-flash:fast")),
        ("vision", Flag(true)),
        ("display_name", Text("DeepSeek V4.1 Flash Fast")),
        ("max_tokens", Number(65536)),
        ("effort", Text("low")),
        ("coder_effort", Text("low")),
    ]),
];

/// MODEL_MAPPINGS as a dict: one dict per model, keys in the table's order.
fn model_mappings(py: Python<'_>) -> PyResult<Bound<'_, PyDict>> {
    let table = PyDict::new(py);
    for (model, fields) in MODEL_MAPPINGS {
        let entry = PyDict::new(py);
        for (key, value) in *fields {
            match *value {
                Text(text) => entry.set_item(key, PyString::new(py, text))?,
                Flag(flag) => entry.set_item(key, PyBool::new(py, flag))?,
                Number(number) => entry.set_item(key, number)?,
            }
        }
        table.set_item(model, entry)?;
    }
    Ok(table)
}

/// The entry itself, not a copy: the run's thinking level is written into it.
#[pyfunction]
#[pyo3(pass_module)]
#[doc = "Get full model information from short name"]
fn get_model_info<'py>(view: &Bound<'py, PyModule>, short_name: Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let table = view.getattr("MODEL_MAPPINGS")?;
    if table.contains(&short_name)? {
        return table.get_item(&short_name);
    }
    // If not found, assume it's already a full model name
    let info = PyDict::new(view.py());
    info.set_item("api_name", &short_name)?;
    info.set_item("vision", true)?;
    info.set_item("display_name", &short_name)?;
    Ok(info.into_any())
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("MODEL_MAPPINGS", model_mappings(m.py())?)?;
    m.add_function(wrap_pyfunction!(get_model_info, m)?)
}
