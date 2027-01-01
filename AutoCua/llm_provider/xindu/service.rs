//! Xindu uses the shared Responses path for Astra tool turns and Chat
//! Completions for plain text and the other models.
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};

const BASE_URL: &str = "https://xindu.xyz/v1";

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
        let shot = if !self.cli_agent && info.call_method1("get", ("vision",))?.is_truthy()? {
            annotated_screenshot_base64
        } else {
            None
        };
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
                args.set_item("reasoning", PyDict::new(py))?;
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
                .call_method1("out_cap", (self.cli_agent, 10000, info))?
                .extract()?,
        };
        body.set_item("max_tokens", cap)?;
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
        let response = session.call_method(
            "post",
            (format!("{BASE_URL}/chat/completions"),),
            Some(&args),
        )?;
        response.call_method0("raise_for_status")?;
        let result = response.call_method0("json")?;
        if !result.call_method1("get", ("error",))?.is_none() {
            return Err(PyValueError::new_err(
                "Xindu returned a Chat Completions error",
            ));
        }
        if tools.is_some() {
            let message = result
                .get_item("choices")?
                .get_item(0)?
                .get_item("message")?;
            let normalized = PyList::empty(py);
            let calls = message.call_method1("get", ("tool_calls",))?;
            if !calls.is_none() {
                let json = py.import("json")?;
                for call in calls.try_iter()? {
                    let call = call?;
                    let function = call.get_item("function")?;
                    let item = PyDict::new(py);
                    item.set_item("id", call.get_item("id")?)?;
                    item.set_item("name", function.get_item("name")?)?;
                    item.set_item(
                        "arguments",
                        json.call_method1("loads", (function.get_item("arguments")?,))?,
                    )?;
                    normalized.append(item)?;
                }
            }
            message.set_item("tool_calls", normalized)?;
        }
        Ok(result)
    }
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<XinduProvider>()
}
