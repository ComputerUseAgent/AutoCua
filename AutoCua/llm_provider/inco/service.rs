//! service: the Inco provider (IncoProvider), which sends one OpenAI-format
//! chat-completions request to Inco and, with tools, folds the reply's tool
//! calls into the shape the loops read.
//!
//! Python imports it as AutoCua.llm_provider.inco.service
//! (llm_provider/inco/__init__.py points that name here). The provider keeps
//! its attributes in its __dict__: the managers swap its `tools` and its
//! `model_info` while it lives.
//!
//! What is Inco's own here is from its docs (platform.inco.ai/docs) and, for
//! the DeepSeek models it serves, from DeepSeek's (api-docs.deepseek.com:
//! Thinking Mode, Create Chat Completion), read 2026-12-28:
//! - what the model thought comes back as `reasoning_content`, and with tools
//!   it goes back on its own turn in every later request (with_thoughts);
//! - every turn is made to call a tool, also while the model thinks: DeepSeek's
//!   own API refuses that, Inco takes it (send_request);
//! - a 429 that says how long to wait is waited out and asked again;
//! - no sampling field is sent: DeepSeek has none while it thinks, and Inco
//!   refuses a field that a model cannot honour.

use pyo3::exceptions::PyException;
use pyo3::prelude::*;
use pyo3::types::{IntoPyDict, PyDict, PyList};

use crate::computer::as_python_class;

type Obj<'py> = Bound<'py, PyAny>;

/// Where every request goes.
const API_URL: &str = "https://api.inco.ai/v1/chat/completions";

/// Whose `provider_meta` a turn carries, when it is this provider's.
const NAME: &str = "inco";

/// The output cap of a model with no table entry (a typed name).
const MAX_TOKENS: i64 = 32768;

/// How many times one request waits out a 429, and the longest one wait may
/// be, in seconds. After that the 429 is the answer.
const WAITS: u32 = 3;
const LONGEST_WAIT: f64 = 60.0;

// Inco API provider for LLM interactions (its docstring is set in register()).
#[pyclass(frozen, dict, weakref, subclass, name = "IncoProvider")]
pub struct IncoProvider;

#[pymethods]
impl IncoProvider {
    /// A bare instance: __init__ fills it in.
    #[new]
    #[pyo3(signature = (*_args, **_kwargs))]
    fn new(_args: &Bound<'_, PyAny>, _kwargs: Option<&Bound<'_, PyDict>>) -> Self {
        IncoProvider
    }

    /// `tools`: OpenAI-format function tools, the model's output contract;
    /// None only for mode="text" (plain prose).
    #[pyo3(signature = (api_key, cli_agent=false, model_info=None, tools=None, max_tokens=None))]
    fn __init__(
        slf: &Bound<'_, Self>,
        api_key: Obj<'_>,
        cli_agent: bool,
        model_info: Option<Obj<'_>>,
        tools: Option<Obj<'_>>,
        max_tokens: Option<Obj<'_>>,
    ) -> PyResult<()> {
        let py = slf.py();
        slf.setattr("api_key", api_key)?;
        slf.setattr("cli_agent", cli_agent)?;
        slf.setattr("model_info", model_info.unwrap_or_else(|| PyDict::new(py).into_any()))?;
        slf.setattr("tools", tools)?;
        slf.setattr("max_tokens", max_tokens)?;
        slf.setattr("session", py.import("requests")?.call_method0("Session")?)
    }

    #[pyo3(signature = (messages, model, annotated_screenshot_base64=None))]
    #[doc = "Send request to Inco API"]
    fn send_request<'py>(
        slf: &Bound<'py, Self>,
        messages: Obj<'py>,
        model: Obj<'py>,
        annotated_screenshot_base64: Option<Obj<'py>>,
    ) -> PyResult<Obj<'py>> {
        let py = slf.py();
        let shared = py.import("AutoCua.llm_provider")?;
        let cli_agent = slf.getattr("cli_agent")?;
        let model_info = slf.getattr("model_info")?;
        let tools = slf.getattr("tools")?;
        let with_tools = tools.is_truthy()?;
        // The table's level for this caller. A typed name has none, and the
        // model then keeps its own default, which is to think.
        let effort = shared.call_method1("entry_value", (&model_info, "effort", &cli_agent))?;
        let thinks = !effort.eq("none")?;

        let messages = with_thoughts(&messages, with_tools && thinks)?;
        // The step's images go into the last message, after its text. The
        // coder gets none.
        let shots = shared.call_method1("screenshots", (annotated_screenshot_base64,))?;
        if shots.is_truthy()? && !cli_agent.is_truthy()? && messages.len() > 1 {
            let last = messages.get_item(messages.len() - 1)?;
            let text = [("type", "text".into_pyobject(py)?.into_any()), ("text", last.get_item("content")?)];
            let parts = PyList::new(py, [text.into_py_dict(py)?])?;
            for shot in shots.try_iter()? {
                let url = [("url", format!("data:image/jpeg;base64,{}", shot?))].into_py_dict(py)?;
                let image = [("type", "image_url".into_pyobject(py)?.into_any()), ("image_url", url.into_any())];
                parts.append(image.into_py_dict(py)?)?;
            }
            last.set_item("content", parts)?;
        }

        let data = PyDict::new(py);
        data.set_item("model", model)?;
        data.set_item("messages", messages)?;
        // The caller's own cap (the memory handoff's 10k), else the model's.
        let max_tokens = slf.getattr("max_tokens")?;
        let max_tokens = match max_tokens.is_truthy()? {
            true => max_tokens,
            false => shared.call_method1("out_cap", (&cli_agent, MAX_TOKENS, &model_info))?,
        };
        data.set_item("max_tokens", max_tokens)?;
        if effort.is_truthy()? {
            data.set_item("reasoning_effort", effort)?;
        }
        if with_tools {
            data.set_item("tools", tools)?;
            // Every turn must call a tool, also while the model thinks.
            // DeepSeek's own API answers 400 to that, Inco takes it: asked
            // something by the user, it gave plain text and no tool with
            // "auto", 4 times of 4, and called `done` with "required", 4 of 4
            // (2026-12-28).
            data.set_item("tool_choice", "required")?;
        }

        let request = PyDict::new(py);
        request.set_item("json", data)?;
        let key = format!("Bearer {}", slf.getattr("api_key")?);
        request.set_item("headers", [("Authorization", key)].into_py_dict(py)?)?;
        request.set_item("timeout", shared.call_method1("http_timeout", (cli_agent,))?)?;
        let result = post(slf.as_any(), &request).map_err(|e| failed(py, e))?;
        if with_tools {
            return normalize_tool_response(result);
        }
        Ok(result)
    }
}

/// The messages to send, each one a copy: the loop keeps its own. A turn's
/// thinking leaves our `provider_meta` and goes back as `reasoning_content`,
/// where the model gave it. DeepSeek answers 400 when a turn comes back without
/// it while it thinks with tools (`every_turn`), so a turn that has none, one
/// of another model or from before the thinking was turned on, gets an empty one.
fn with_thoughts<'py>(messages: &Obj<'py>, every_turn: bool) -> PyResult<Bound<'py, PyList>> {
    let py = messages.py();
    let sent = PyList::empty(py);
    for message in messages.try_iter()? {
        let message = message?.cast_into::<PyDict>()?.copy()?;
        let meta = message.call_method1("pop", ("provider_meta", py.None()))?;
        let role = message.get_item("role")?;
        if role.is_some_and(|role| role.eq("assistant").unwrap_or(false)) {
            let own = meta.is_truthy()? && meta.call_method1("get", ("provider",))?.eq(NAME)?;
            if own {
                message.set_item("reasoning_content", meta.get_item("reasoning_content")?)?;
            } else if every_turn {
                message.set_item("reasoning_content", "")?;
            }
        }
        sent.append(message)?;
    }
    Ok(sent)
}

/// The API's answer as JSON. Over the workspace's limits a minute, or with the
/// model at capacity, Inco answers 429 and says in Retry-After how many seconds
/// to wait, and that asking sooner does not help: the request waits that long
/// and is sent again, so the run slows down instead of ending. The monthly
/// spend limit is a 429 without it, and is the answer at once.
fn post<'py>(slf: &Obj<'py>, request: &Bound<'py, PyDict>) -> PyResult<Obj<'py>> {
    let py = slf.py();
    let mut waits = 0;
    loop {
        let response = slf.getattr("session")?.call_method("post", (API_URL,), Some(request))?;
        let limited = response.getattr("status_code")?.eq(429)?;
        let wait = response.getattr("headers")?.call_method1("get", ("Retry-After",))?;
        let wait = wait.extract::<String>().ok().and_then(|seconds| seconds.trim().parse::<f64>().ok());
        match wait.filter(|seconds| limited && waits < WAITS && seconds.is_finite()) {
            Some(seconds) => {
                waits += 1;
                let seconds = seconds.clamp(1.0, LONGEST_WAIT);
                println!("Inco: over the account's limit a minute, or the model is full; waiting {seconds:.0} s");
                py.import("time")?.call_method1("sleep", (seconds,))?;
            }
            None => {
                response.call_method0("raise_for_status")?;
                return response.call_method0("json");
            }
        }
    }
}

/// A failed request as the managers print it: what `requests` said, then the
/// API's own answer. Any other error passes on untouched.
fn failed(py: Python<'_>, e: PyErr) -> PyErr {
    let kind = py.import("requests").and_then(|requests| requests.getattr("RequestException"));
    if !kind.is_ok_and(|kind| e.matches(py, kind).unwrap_or(false)) {
        return e;
    }
    let error = e.value(py);
    let mut message = format!("Inco API request failed: {error}");
    if let Ok(answer) = error.getattr("response").and_then(|response| response.getattr("text")) {
        message += &format!("\nResponse: {answer}");
    }
    let failure = PyException::new_err(message);
    failure.set_cause(py, Some(e));
    failure
}

#[pyfunction]
#[pyo3(name = "_normalize_tool_response")]
#[doc = "Normalize an OpenAI-format tool-call response: keep the usual\n\
choices/message shape but replace tool_calls with\n\
[{\"id\", \"name\", \"arguments\": dict}] (arguments JSON-decoded). The `id` is\n\
echoed back by the loop so each tool result matches its call.\n\
\n\
What the model thought is kept as `provider_meta`: the loop stores it with the\n\
step, and it goes back on that turn (with_thoughts)."]
fn normalize_tool_response(result: Obj<'_>) -> PyResult<Obj<'_>> {
    let py = result.py();
    let message = result.get_item("choices")?.get_item(0)?.get_item("message")?;
    let get = |from: &Obj<'_>, key: &str| from.call_method1("get", (key,)).map(|value| value.unbind());
    let calls = PyList::empty(py);
    let listed = get(&message, "tool_calls")?.into_bound(py);
    if listed.is_truthy()? {
        for (i, call) in listed.try_iter()?.enumerate() {
            let call = call?;
            let function = call.get_item("function")?;
            // Arguments that are no JSON object leave the call with none.
            let arguments = get(&function, "arguments")?.into_bound(py);
            let arguments = match arguments.is_instance_of::<PyDict>() {
                true => Ok(arguments),
                false => py.import("json")?.call_method1("loads", (arguments,)),
            };
            let arguments = arguments.ok().and_then(|given| given.cast_into::<PyDict>().ok());
            let id = get(&call, "id")?.into_bound(py);
            let normalized = PyDict::new(py);
            match id.is_truthy()? {
                true => normalized.set_item("id", id)?,
                false => normalized.set_item("id", format!("call_{i}"))?,
            }
            normalized.set_item("name", get(&function, "name")?)?;
            normalized.set_item("arguments", arguments.unwrap_or_else(|| PyDict::new(py)))?;
            calls.append(normalized)?;
        }
    }
    let reply = PyDict::new(py);
    let content = get(&message, "content")?.into_bound(py);
    reply.set_item("content", if content.is_truthy()? { content } else { "".into_pyobject(py)?.into_any() })?;
    reply.set_item("tool_calls", calls)?;
    let thought = get(&message, "reasoning_content")?.into_bound(py);
    if thought.is_truthy()? {
        let meta = PyDict::new(py);
        meta.set_item("provider", NAME)?;
        meta.set_item("reasoning_content", thought)?;
        reply.set_item("provider_meta", meta)?;
    }
    let normalized = PyDict::new(py);
    normalized.set_item("choices", [[("message", reply)].into_py_dict(py)?])?;
    normalized.set_item("usage", get(&result, "usage")?)?;
    Ok(normalized.into_any())
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let class = m.py().get_type::<IncoProvider>();
    as_python_class(&class, &m.name()?)?;
    class.setattr("__doc__", "Inco API provider for LLM interactions (OpenAI-compatible chat completions)")?;
    m.add("IncoProvider", class)?;
    m.add_function(wrap_pyfunction!(normalize_tool_response, m)?)
}
