//! view: the GitHub Copilot models' table (MODEL_MAPPINGS), the lookup that
//! gives a model's entry by its short name, and the list the app's and the
//! extension's pickers offer (listed_models).

use pyo3::exceptions::PyException;
use pyo3::prelude::*;
use pyo3::types::PyDict;

use super::available;

// One line per model: Copilot's own id for it and the name to show. To add
// one, copy a line and change it, and give it its thinking levels in
// ../thinking.json.
//
// Which models a person has is up to their plan, and in a company up to its
// admin, so not everyone has all of these: the pickers leave out the others
// (available.rs). A run with a model they do not have is answered with the list
// of those they do (service.rs, look_up), and any id of that list can be given
// as the model name.
//
// GitHub's own list, read on 2026-12-31:
// https://docs.github.com/en/copilot/reference/ai-models/supported-models
const MODELS: &[(&str, &str)] = &[
    ("claude-opus-5.6", "Claude Opus 5.6"),
    ("claude-opus-5.5", "Claude Opus 5.5"),
    ("claude-sonnet-5.6", "Claude Sonnet 5.6"),
    ("claude-sonnet-5.5", "Claude Sonnet 5.5"),
    ("claude-sonnet-5", "Claude Sonnet 5"),
    ("claude-haiku-5.5", "Claude Haiku 5.5"),
    ("gpt-6.3-astra", "GPT-6.3 Astra"),
    ("gpt-6.2-astra", "GPT-6.2 Astra"),
    ("gpt-6.2-sol", "GPT-6.2 Sol"),
    ("gpt-6.1-sol", "GPT-6.1 Sol"),
    ("gpt-6.1-terra", "GPT-6.1 Terra"),
    ("gpt-6-astra", "GPT-6 Astra"),
    ("gpt-6-sol", "GPT-6 Sol"),
    ("gpt-6-luna", "GPT-6 Luna"),
    ("gpt-5.6-sol", "GPT-5.6 Sol"),
    ("gpt-5.6-luna", "GPT-5.6 Luna"),
    ("gpt-5.3-codex", "GPT-5.3-Codex"),
    ("gemini-4-carbon", "Gemini 4 Carbon"),
    ("gemini-4-hydrogen", "Gemini 4 Hydrogen"),
    ("gemini-4-neon", "Gemini 4 Neon"),
    ("grok-4.7", "Grok 4.7"),
];

/// A model's entry. The settings go by its family, so a typed name gets the
/// same ones as a name of the table. They are OpenRouter's for these families
/// (../openrouter/view.rs says why each is as it is). Two are only a wish here,
/// since Copilot's own model list has the last word: `max_tokens`, how long one
/// answer may be, and `effort`, how hard the model thinks (service.rs,
/// Endpoint).
fn entry<'py>(py: Python<'py>, id: &str, name: &str) -> PyResult<Bound<'py, PyDict>> {
    let made = PyDict::new(py);
    made.set_item("api_name", id)?;
    if id.starts_with("gpt") {
        // One forced tool holds the whole turn (../responses.rs). Without it a
        // GPT writes its notes and hardly acts, and Copilot knows no "required".
        made.set_item("async_tools", true)?;
        made.set_item("step_call", true)?;
    }
    made.set_item("vision", true)?;
    made.set_item("display_name", name)?;
    made.set_item("max_tokens", 32768)?;
    made.set_item("effort", "low")?;
    if id.starts_with("claude") {
        made.set_item("tool_choice", "auto")?;
    }
    Ok(made)
}

/// A model's entry by its short name. A name the table does not have is taken
/// as Copilot's own id.
#[pyfunction]
#[pyo3(pass_module)]
fn get_model_info<'py>(m: &Bound<'py, PyModule>, short_name: &str) -> PyResult<Bound<'py, PyAny>> {
    let table = m.getattr("MODEL_MAPPINGS")?;
    if table.contains(short_name)? {
        return table.get_item(short_name);
    }
    Ok(entry(m.py(), short_name, short_name)?.into_any())
}

/// The models of the table that this person's Copilot has. With none, the error
/// says why, in words for that person.
#[pyfunction]
#[pyo3(pass_module)]
fn listed_models<'py>(m: &Bound<'py, PyModule>) -> PyResult<Bound<'py, PyDict>> {
    let has = available::ids(m.py())?;
    let table = m.getattr("MODEL_MAPPINGS")?;
    let listed = PyDict::new(m.py());
    for (id, _) in MODELS.iter().filter(|(id, _)| has.iter().any(|own| own == id)) {
        listed.set_item(id, table.get_item(id)?)?;
    }
    if listed.is_empty() {
        let none = "Your GitHub Copilot has none of AutoCua's models. In a company, its Copilot admin turns models on.";
        return Err(PyException::new_err(none));
    }
    Ok(listed)
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    // The manager writes the run's thinking level into it (../llm_manager.rs,
    // apply_thinking).
    let table = PyDict::new(m.py());
    for (id, name) in MODELS {
        table.set_item(id, entry(m.py(), id, name)?)?;
    }
    m.add("MODEL_MAPPINGS", table)?;
    m.add_function(wrap_pyfunction!(get_model_info, m)?)?;
    m.add_function(wrap_pyfunction!(listed_models, m)?)
}
