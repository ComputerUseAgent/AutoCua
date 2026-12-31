//! available: the models this person's GitHub Copilot has. Not everyone has the
//! whole table (view.rs): their plan decides, and in a company its Copilot admin.
//!
//! GitHub's own program lists them (models.list). No model is called for that,
//! so it costs nothing. The app's and the extension's pickers show only these
//! (view.rs, listed_models), and a run starts only with one of them (service.rs,
//! look_up).

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use pyo3::exceptions::PyException;
use pyo3::prelude::*;
use serde_json::{json, Value};

use super::service::{find, Program};

/// The longest wait for the pickers' list, about 3 seconds as a rule. The
/// extension gives the app 10 (background.js).
const WAIT: Duration = Duration::from_secs(8);

/// How long a "no" stands. After it the program is asked again, so a sign-in
/// shows without a restart; the extension asks each time a menu opens.
const AGAIN: Duration = Duration::from_secs(3);

/// What the program said last, and when: the models' ids, or why there are none.
static SAID: Mutex<Option<(Instant, Result<Vec<String>, String>)>> = Mutex::new(None);

/// The ids of this person's models, for the pickers. The program is asked once,
/// then they are known for as long as AutoCua is open.
pub(super) fn ids(py: Python<'_>) -> PyResult<Vec<String>> {
    let path = find(py)?;
    let key = py.import("AutoCua.llm_provider.llm_manager")?.getattr("_key")?;
    let token = key.call1((py.None(), "COPILOT_GITHUB_TOKEN"))?.extract::<Option<String>>()?.unwrap_or_default();
    let answer = py.detach(|| {
        // Whoever asks meanwhile waits here for the same answer.
        let mut said = SAID.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((when, answer)) = &*said {
            if answer.is_ok() || when.elapsed() < AGAIN {
                return answer.clone();
            }
        }
        let list = Program::start(&path, &token, WAIT).and_then(|mut program| models(&mut program, &token));
        let answer = list
            .map(|models| models.iter().filter_map(|model| model["id"].as_str().map(String::from)).collect())
            .map_err(|e| Python::attach(|py| e.value(py).to_string()));
        *said = Some((Instant::now(), answer.clone()));
        answer
    });
    answer.map_err(PyException::new_err)
}

/// The models `program` lists that this person can use now, each with what it
/// takes. It is the program's first question.
pub(super) fn models(program: &mut Program, token: &str) -> PyResult<Vec<Value>> {
    // Copilot is told who is asking: AutoCua, and its version.
    let version = Python::attach(|py| -> PyResult<String> {
        py.import("importlib.metadata")?.call_method1("version", ("AutoCua",))?.extract()
    });
    let version = version.unwrap_or_else(|_| "dev".into());
    program.ask("connect", json!({"clientInfo": {"editorName": "AutoCua", "editorVersion": version}}))?;
    let list = program.ask("models.list", json!({})).map_err(|e| {
        let said = e.to_string().to_lowercase();
        if said.contains("authenticat") || said.contains("\"status\":401") {
            // The program says the same when it cannot reach GitHub to check.
            let how = if token.is_empty() {
                "GitHub Copilot is not signed in, or this computer is offline. In a terminal, once: copilot login"
            } else {
                "GitHub does not take the token in COPILOT_GITHUB_TOKEN, or this computer is offline."
            };
            return PyException::new_err(format!("{how}\n{e}"));
        }
        e
    })?;
    // GitHub's own picker goes by this rule: a model with a policy can be used
    // once that is "enabled". "disabled" is the admin's no, "unconfigured" waits
    // for a yes. "auto" is no model: with it Copilot picks one by itself.
    let can = |model: &&Value| model["policy"].is_null() || model["policy"]["state"] == "enabled";
    let models = list["models"].as_array().into_iter().flatten();
    Ok(models.filter(can).filter(|model| model["id"] != "auto").cloned().collect())
}
