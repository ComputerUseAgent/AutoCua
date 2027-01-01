//! The static model picker must work before a key is saved.
use pyo3::prelude::*;
use pyo3::types::PyDict;

const MODELS: &[(&str, &str)] = &[
    ("gpt-6.3-astra", "GPT-6.3 Astra"),
    ("claude-opus-5-6", "Claude Opus 5.6"),
    ("gemini-4-argon", "Gemini 4 Argon"),
    ("gemini-4-neon", "Gemini 4 Neon"),
    ("gemini-4-carbon", "Gemini 4 Carbon"),
    ("gemini-4-hydrogen", "Gemini 4 Hydrogen"),
];

fn entry<'py>(py: Python<'py>, id: &str, name: &str) -> PyResult<Bound<'py, PyDict>> {
    let info = PyDict::new(py);
    info.set_item("api_name", id)?;
    info.set_item("display_name", name)?;
    // Only enable images for entries marked as vision-capable in the gateway catalog.
    info.set_item("vision", matches!(id, "gpt-6.3-astra" | "gemini-4-argon"))?;
    if id == "gpt-6.3-astra" {
        info.set_item("async_tools", true)?;
        info.set_item("step_call", true)?;
    }
    if id == "claude-opus-5-6" {
        info.set_item("tool_choice", "auto")?;
    }
    Ok(info)
}

#[pyfunction(pass_module)]
fn get_model_info<'py>(m: &Bound<'py, PyModule>, short_name: &str) -> PyResult<Bound<'py, PyAny>> {
    let table = m.getattr("MODEL_MAPPINGS")?;
    if table.contains(short_name)? {
        return table.get_item(short_name);
    }
    Ok(entry(m.py(), short_name, short_name)?.into_any())
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let table = PyDict::new(m.py());
    for &(id, name) in MODELS {
        table.set_item(id, entry(m.py(), id, name)?)?;
    }
    m.add("MODEL_MAPPINGS", table)?;
    m.add_function(wrap_pyfunction!(get_model_info, m)?)
}
