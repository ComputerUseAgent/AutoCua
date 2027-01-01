//! view: the Xindu models' table (MODEL_MAPPINGS) and the lookup that gives a
//! model's entry by its short name.
//!
//! Python imports it as AutoCua.llm_provider.xindu.view
//! (llm_provider/xindu/__init__.py points that name here).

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

// Xindu (https://xindu.xyz/v1) is a gateway: one key for the models of many
// labs. Any other id from https://xindu.xyz/en/models can be typed as the model
// name and is sent as is. Each model's page there says what it takes: these
// five take images and tools (read 2027-01-01, not tried with a key).
//
// max_tokens: how long one answer may be, its thinking included, for every
// agent and the coder. 32768, not the models' own maximum: Xindu sets an
// estimated cost aside before each request, more for a larger number, and
// answers 402 when the account does not hold it.
// effort: the thinking level every agent and the coder send. The run's own
// level (llm_provider/thinking.json) is written over it.

// One block per model, in the table's order, and in each block the entry's
// keys in their order. To add a Xindu model, copy a block and change its
// values: Text("..."), Flag(true) / Flag(false) and Number(32768), and give it
// its levels in thinking.json. The app rebuilds this file by itself on its
// next start.
const MODEL_MAPPINGS: &[(&str, &[(&str, Value)])] = &[
    // With tools it runs on the Responses endpoint (`async_tools`), and the
    // notes and all actions of a turn are one call (`step_call`, see STEP in
    // ../responses.rs).
    ("gpt-6.3-astra", &[
        ("api_name", Text("gpt-6.3-astra")),
        ("async_tools", Flag(true)),
        ("step_call", Flag(true)),
        ("vision", Flag(true)),
        ("display_name", Text("GPT-6.3 Astra")),
        ("max_tokens", Number(32768)),
        ("effort", Text("low")),
    ]),
    // tool_choice "auto": Opus 5.6 refuses a forced call.
    ("claude-opus-5.6", &[
        ("api_name", Text("claude-opus-5-6")),
        ("vision", Flag(true)),
        ("display_name", Text("Claude Opus 5.6")),
        ("max_tokens", Number(32768)),
        ("effort", Text("low")),
        ("tool_choice", Text("auto")),
    ]),
    ("gemini-4-neon", &[
        ("api_name", Text("gemini-4-neon")),
        ("vision", Flag(true)),
        ("display_name", Text("Gemini 4 Neon")),
        ("max_tokens", Number(32768)),
        ("effort", Text("low")),
    ]),
    ("gemini-4-carbon", &[
        ("api_name", Text("gemini-4-carbon")),
        ("vision", Flag(true)),
        ("display_name", Text("Gemini 4 Carbon")),
        ("max_tokens", Number(32768)),
        ("effort", Text("low")),
    ]),
    ("gemini-4-hydrogen", &[
        ("api_name", Text("gemini-4-hydrogen")),
        ("vision", Flag(true)),
        ("display_name", Text("Gemini 4 Hydrogen")),
        ("max_tokens", Number(32768)),
        ("effort", Text("low")),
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
