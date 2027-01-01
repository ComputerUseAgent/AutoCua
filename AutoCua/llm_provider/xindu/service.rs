//! service: the Xindu provider (XinduProvider). Xindu uses the shared Responses
//! path for Astra tool turns and Chat Completions for plain text and the other
//! models.
//!
//! Python imports it as AutoCua.llm_provider.xindu.service
//! (llm_provider/xindu/__init__.py points that name here).
//!
//! What is Xindu's own here is from its docs (xindu.xyz/en/docs: API reference,
//! Format conversion, Common errors), read 2027-01-01 and not tried with a key:
//! - the thinking level goes as `reasoning_effort`, on Responses as
//!   `reasoning.effort`;
//! - a picture goes as a data: URL;
//! - a refused request says why in its body, so the error carries it (failed).
use pyo3::exceptions::PyException;
use pyo3::prelude::*;
use pyo3::types::{IntoPyDict, PyDict, PyList};

const BASE_URL: &str = "https://xindu.xyz/v1";

/// The output cap of a model with no table entry (a typed name).
const MAX_TOKENS: usize = 32768;

#[pyclass(module = "AutoCua.llm_provider.xindu.service")]
struct XinduProvider {
    api_key: String,
    cli_agent: bool,
    #[pyo3(get, set)]
    model_info: Py<PyAny>,
    #[pyo3(get, set)]
    tools: Option<Py<PyAny>>,
    max_tokens: Option<usize>,
    session: Py<PyAny>,
}

#[pymethods]
impl XinduProvider {
    #[new]
    #[pyo3(signature = (api_key, cli_agent=false, model_info=None, tools=None, max_tokens=None))]
    fn new(
        py: Python<'_>,
        api_key: String,
        cli_agent: bool,
        model_info: Option<Py<PyAny>>,
        tools: Option<Py<PyAny>>,
        max_tokens: Option<usize>,
    ) -> PyResult<Self> {
        Ok(Self {
            api_key,
            cli_agent,
            model_info: model_info.unwrap_or_else(|| PyDict::new(py).into_any().unbind()),
            tools,
            max_tokens,
            session: py.import("requests")?.call_method0("Session")?.unbind(),
        })
    }

    #[pyo3(signature = (messages, model, annotated_screenshot_base64=None))]
    fn send_request<'py>(
        &self,
        py: Python<'py>,
        messages: &Bound<'py, PyAny>,
        model: &str,
        annotated_screenshot_base64: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let llm = py.import("AutoCua.llm_provider")?;
        let responses = llm.getattr("responses")?;
        let info = self.model_info.bind(py);
        let tools = self.tools.as_ref().map(|t| t.bind(py));
        let session = self.session.bind(py);
        // The coder gets no picture.
        let shot = annotated_screenshot_base64.filter(|_| !self.cli_agent);
        // The table's level for this caller. A typed name has none, and the
        // model then keeps its own default.
        let effort = llm.call_method1("entry_value", (info, "effort", self.cli_agent))?;
        if let Some(tools) = tools {
            if responses
                .call_method1("async_route", (info,))?
                .is_truthy()?
            {
                let args = PyDict::new(py);
                args.set_item("session", session)?;
                args.set_item("url", format!("{BASE_URL}/responses"))?;
                args.set_item("api_key", &self.api_key)?;
                args.set_item("error_prefix", "Xindu API request failed")?;
                args.set_item("model", model)?;
                args.set_item("messages", messages)?;
                args.set_item("shot", shot)?;
                args.set_item("cli_agent", self.cli_agent)?;
                args.set_item("tools", tools)?;
                args.set_item("info", info)?;
                let reasoning = PyDict::new(py);
                if effort.is_truthy()? {
                    reasoning.set_item("reasoning", [("effort", &effort)].into_py_dict(py)?)?;
                }
                args.set_item("reasoning", reasoning)?;
                let extra = PyDict::new(py);
                extra.set_item("store", false)?;
                args.set_item("extra", extra)?;
                args.set_item("provider_tag", py.None())?;
                return responses.call_method("send", (), Some(&args));
            }
        }

        if let Some(shot) = shot {
            let last = messages.get_item(-1)?;
            if last.get_item("role")?.eq("user")? {
                let content = last.get_item("content")?;
                let blocks = if content.is_instance_of::<PyList>() {
                    content.cast_into::<PyList>()?
                } else {
                    let text = PyDict::new(py);
                    text.set_item("type", "text")?;
                    text.set_item("text", content)?;
                    PyList::new(py, [text])?
                };
                for image in llm.call_method1("screenshots", (shot,))?.try_iter()? {
                    let url = PyDict::new(py);
                    url.set_item("url", format!("data:image/jpeg;base64,{}", image?))?;
                    let block = PyDict::new(py);
                    block.set_item("type", "image_url")?;
                    block.set_item("image_url", url)?;
                    blocks.append(block)?;
                }
                last.set_item("content", blocks)?;
            }
        }
        let body = PyDict::new(py);
        body.set_item("model", model)?;
        body.set_item("messages", messages)?;
        let cap = match self.max_tokens {
            Some(cap) => cap,
            None => llm
                .call_method1("out_cap", (self.cli_agent, MAX_TOKENS, info))?
                .extract()?,
        };
        body.set_item("max_tokens", cap)?;
        if effort.is_truthy()? {
            body.set_item("reasoning_effort", effort)?;
        }
        if let Some(tools) = tools {
            body.set_item("tools", tools)?;
            body.set_item(
                "tool_choice",
                info.call_method1("get", ("tool_choice", "required"))?,
            )?;
        }
        let headers = PyDict::new(py);
        headers.set_item("Authorization", format!("Bearer {}", self.api_key))?;
        let args = PyDict::new(py);
        args.set_item("headers", headers)?;
        args.set_item("json", body)?;
        args.set_item(
            "timeout",
            llm.call_method1("http_timeout", (self.cli_agent,))?,
        )?;
        let result = post(session, &args).map_err(|e| failed(py, e))?;
        if tools.is_some() {
            let message = result
                .get_item("choices")?
                .get_item(0)?
                .get_item("message")?;
            message.set_item("tool_calls", tool_calls(&message)?)?;
        }
        Ok(result)
    }
}

/// The gateway's answer to one Chat Completions request, as JSON. One that
/// holds an `error` is a failure too, whatever its status.
fn post<'py>(session: &Bound<'py, PyAny>, args: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyAny>> {
    let response = session.call_method(
        "post",
        (format!("{BASE_URL}/chat/completions"),),
        Some(args),
    )?;
    response.call_method0("raise_for_status")?;
    let result = response.call_method0("json")?;
    let error = result.call_method1("get", ("error",))?;
    if !error.is_none() {
        return Err(PyException::new_err(format!("Xindu API request failed: {error}")));
    }
    Ok(result)
}

/// A failed request as the managers print it: what `requests` said, then the
/// gateway's own answer. Any other error passes on untouched.
fn failed(py: Python<'_>, e: PyErr) -> PyErr {
    let kind = py.import("requests").and_then(|requests| requests.getattr("RequestException"));
    if !kind.is_ok_and(|kind| e.matches(py, kind).unwrap_or(false)) {
        return e;
    }
    let error = e.value(py);
    let mut message = format!("Xindu API request failed: {error}");
    if let Ok(answer) = error.getattr("response").and_then(|response| response.getattr("text")) {
        message += &format!("\nResponse: {answer}");
    }
    let failure = PyException::new_err(message);
    failure.set_cause(py, Some(e));
    failure
}

/// The reply's tool calls as the loops read them: [{"id", "name", "arguments":
/// dict}]. Arguments that are no JSON object leave the call with none, so one
/// bad call never costs the others.
fn tool_calls<'py>(message: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyList>> {
    let py = message.py();
    let calls = PyList::empty(py);
    let listed = message.call_method1("get", ("tool_calls",))?;
    if !listed.is_truthy()? {
        return Ok(calls);
    }
    for (i, call) in listed.try_iter()?.enumerate() {
        let call = call?;
        let function = call.get_item("function")?;
        let arguments = function.call_method1("get", ("arguments",))?;
        let arguments = match arguments.is_instance_of::<PyDict>() {
            true => Ok(arguments),
            false => py.import("json")?.call_method1("loads", (arguments,)),
        };
        let arguments = arguments.ok().and_then(|given| given.cast_into::<PyDict>().ok());
        let id = call.call_method1("get", ("id",))?;
        let item = PyDict::new(py);
        match id.is_truthy()? {
            true => item.set_item("id", id)?,
            false => item.set_item("id", format!("call_{i}"))?,
        }
        item.set_item("name", function.call_method1("get", ("name",))?)?;
        item.set_item("arguments", arguments.unwrap_or_else(|| PyDict::new(py)))?;
        calls.append(item)?;
    }
    Ok(calls)
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<XinduProvider>()
}
