//! service: the Together AI provider (TogetherProvider), which sends the
//! OpenAI-format chat-completions request to Together's API and, when tools
//! are on, folds the reply's tool calls into the shape the loops read.
//!
//! The Rust copy of llm_provider/together/service.py. Python imports it under
//! its old dotted name, AutoCua.llm_provider.together.service
//! (llm_provider/together/__init__.py points that name here), and finds the
//! same names in the same order, with the same values, return values and
//! errors.
//! Python's own rules decide every result, so they are called, not
//! imitated: json, the builtins, the str, dict and list methods, the
//! operators, the comparisons and the f-strings.
//!
//! service.py did its work when it was imported; here that is two steps.
//! register() gives the module _build. Then the loader binds what
//! service.py's import lines bound (json, requests, Dict, Any, Optional,
//! entry_value, http_timeout, out_cap, screenshots) and calls _build(), which runs the
//! rest of service.py's lines in their order: the class, then the function.
//!
//! Every global a line reads (json, requests, http_timeout, out_cap,
//! screenshots, _normalize_tool_response, len, str, isinstance, enumerate,
//! ...) is read from this module at that moment, as Python reads a global,
//! so a caller or a test that replaces one is obeyed. The provider keeps its
//! attributes in its __dict__ (the tool_choice it sends, _tool_choice, too),
//! and its methods reach them through the instance, so a subclass or a
//! patched attribute (the session) is obeyed. An error is raised the way
//! Python's raise statement raises it, so the error being handled at that
//! moment becomes its __context__.

use pyo3::exceptions::PyTypeError;
use pyo3::prelude::*;
use pyo3::pyclass::CompareOp;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyBool, PyDict, PyFloat, PyIterator, PyList, PyString, PyTuple};

use crate::computer::{as_python_class, unpack2, Handling};
use crate::ios::controller::{self, caught, now};
use crate::memory_compression::{format_value, join_str};

type Obj<'py> = Bound<'py, PyAny>;

/// TogetherProvider's docstring.
const CLASS_DOC: &str = "Together AI API provider for LLM interactions (OpenAI-compatible chat completions)";

/// The line of service.py the class statement is on: the class's
/// __firstlineno__ from Python 3.13.
const CLASS_LINE: i32 = 6;

/// What the class's methods set through self, sorted: the class's
/// __static_attributes__ from Python 3.13.
const STATIC_ATTRIBUTES: [&str; 8] =
    ["_tool_choice", "api_key", "api_url", "cli_agent", "max_tokens", "model_info", "session", "tools"];

/// Where every request goes.
const API_URL: &str = "https://api.together.xyz/v1/chat/completions";

/// This module, as registered: its globals are read from it at run time.
static MODULE: PyOnceLock<Py<PyModule>> = PyOnceLock::new();

fn module(py: Python<'_>) -> PyResult<Bound<'_, PyModule>> {
    MODULE
        .get_or_try_init(py, || py.import(format!("{}.together.service", super::super::NATIVE)).map(Bound::unbind))
        .map(|m| m.bind(py).clone())
}

// ---------------------------------------------------------------------------
// Python's statements (the shared ones in lib.rs's ios::controller, given
// this module)
// ---------------------------------------------------------------------------

/// One of this module's globals (or a builtin), read now, as Python reads a
/// global name. A missing one is Python's NameError, naming the name.
fn g<'py>(py: Python<'py>, wanted: &str) -> PyResult<Obj<'py>> {
    controller::name(&module(py)?, wanted)
}

/// `isinstance(value, <kind>)`: isinstance and the class read from this
/// module now, then the truth of the answer.
fn isinstance(value: &Obj<'_>, kind: &str) -> PyResult<bool> {
    controller::isinstance(&module(value.py())?, value, kind)
}

/// `raise <kind>(<message>)`: the global `kind` read first, then the message
/// made, then the error made and raised, in Python's order.
fn throw<'py>(py: Python<'py>, kind: &str, message: impl FnOnce() -> PyResult<Obj<'py>>) -> PyErr {
    match module(py) {
        Ok(m) => controller::throw(&m, kind, message),
        Err(e) => e,
    }
}

/// An `except Exception:` block: `body` runs while `e` is being handled,
/// with Exception read from this module as Python reads it there. What does
/// not match passes on untouched.
fn except_exception<T>(py: Python<'_>, e: PyErr, body: impl FnOnce(&PyErr) -> PyResult<T>) -> PyResult<T> {
    controller::except_exception(&module(py)?, e, body)
}

/// A str constant.
fn lit<'py>(py: Python<'py>, value: &str) -> Obj<'py> {
    PyString::new(py, value).into_any()
}

fn none(py: Python<'_>) -> Obj<'_> {
    py.None().into_bound(py)
}

/// `a or b`: a when it is true, else b, made only then.
fn or<'py>(a: Obj<'py>, b: impl FnOnce() -> PyResult<Obj<'py>>) -> PyResult<Obj<'py>> {
    if a.is_truthy()? {
        Ok(a)
    } else {
        b()
    }
}

/// `{}`, a new empty dict.
fn empty_dict(py: Python<'_>) -> Obj<'_> {
    PyDict::new(py).into_any()
}

/// `value.get(key)`, the method looked up when it is called.
fn get<'py>(value: &Obj<'py>, key: &str) -> PyResult<Obj<'py>> {
    value.call_method1("get", (key,))
}

/// `value.get(key, default)`.
fn get_or<'py>(value: &Obj<'py>, key: &str, default: Obj<'py>) -> PyResult<Obj<'py>> {
    value.call_method1("get", (key, default))
}

/// A dict display with str keys, built in the display's order.
fn dict<'py>(py: Python<'py>, items: &[(&str, &Obj<'py>)]) -> PyResult<Obj<'py>> {
    let made = PyDict::new(py);
    for (key, value) in items {
        made.set_item(PyString::intern(py, key), value)?;
    }
    Ok(made.into_any())
}

/// A list display of one item.
fn list1<'py>(item: Obj<'py>) -> PyResult<Obj<'py>> {
    Ok(PyList::new(item.py(), [item])?.into_any())
}

/// Whether a comprehension takes iter() a second time of the iterator it
/// loops over: Python 3.13's code does, 3.12's and 3.14's loop over it as it
/// is.
fn iter_again(py: Python<'_>) -> bool {
    let version = py.version_info();
    version >= (3, 13) && version < (3, 14)
}

/// What a comprehension loops over: iter() of `source`, then on Python
/// 3.13 iter() of that again.
fn comprehension<'py>(source: &Obj<'py>) -> PyResult<Bound<'py, PyIterator>> {
    let items = source.try_iter()?;
    if iter_again(source.py()) {
        return items.try_iter();
    }
    Ok(items)
}

/// An f-string, made as Python makes one: each {value} is formatted the
/// moment it is reached (format(value, '')), and the pieces are joined at
/// the end.
struct Fmt<'py> {
    py: Python<'py>,
    pieces: Vec<Obj<'py>>,
}

impl<'py> Fmt<'py> {
    fn new(py: Python<'py>) -> Self {
        Fmt { py, pieces: Vec::new() }
    }

    /// A literal part.
    fn s(mut self, part: &str) -> Self {
        self.pieces.push(lit(self.py, part));
        self
    }

    /// A {value} part.
    fn v(mut self, value: &Obj<'py>) -> PyResult<Self> {
        self.pieces.push(format_value(value, "")?.into_any());
        Ok(self)
    }

    fn done(self) -> PyResult<Obj<'py>> {
        let pieces: Vec<&Obj<'py>> = self.pieces.iter().collect();
        Ok(join_str(self.py, &pieces)?.into_any())
    }
}

/// A str tuple of names, as a constant tuple of service.py holds them.
fn names<'py>(py: Python<'py>, items: &[&str]) -> PyResult<Bound<'py, PyTuple>> {
    PyTuple::new(py, items.iter().map(|item| PyString::intern(py, item)))
}

/// A def's parameters bound to a call's arguments, as Python binds them:
/// the positional ones first, then the keywords; each slot is the argument
/// given, or None where the def's default applies. `selfs` is 1 for a
/// method, whose self Python counts in its messages.
fn bind<'py>(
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
// TogetherProvider
// ---------------------------------------------------------------------------

/// `self.<name>`, through the instance, as Python reads it.
fn attr<'py>(slf: &Obj<'py>, name: &str) -> PyResult<Obj<'py>> {
    slf.getattr(name)
}

// Together AI API provider for LLM interactions (OpenAI-compatible chat
// completions) (its docstring is CLASS_DOC, set in register()).
#[pyclass(frozen, dict, weakref, subclass, name = "TogetherProvider")]
pub struct TogetherProvider;

#[pymethods]
impl TogetherProvider {
    /// A bare instance, as object.__new__ gave: __init__ fills it in.
    #[new]
    #[pyo3(
        signature = (*_args, **_kwargs),
        text_signature = "(api_key, cli_agent=False, model_info=None, tools=None, max_tokens=None)"
    )]
    fn new(_args: &Bound<'_, PyTuple>, _kwargs: Option<&Bound<'_, PyDict>>) -> Self {
        TogetherProvider
    }

    #[pyo3(signature = (*args, **kwargs))]
    fn __init__(slf: &Bound<'_, Self>, args: &Bound<'_, PyTuple>, kwargs: Option<&Bound<'_, PyDict>>) -> PyResult<()> {
        let py = slf.py();
        let me = slf.as_any();
        let params = ["api_key", "cli_agent", "model_info", "tools", "max_tokens"];
        let slots = bind("TogetherProvider.__init__", 1, args, kwargs, &params, 1)?;
        let mut slots = slots.into_iter();
        let mut next = || slots.next().flatten();
        let api_key = next().unwrap_or_else(|| none(py));
        let cli_agent = next().unwrap_or_else(|| PyBool::new(py, false).to_owned().into_any());
        let model_info = next().unwrap_or_else(|| none(py));
        let tools = next().unwrap_or_else(|| none(py));
        let max_tokens = next().unwrap_or_else(|| none(py));

        me.setattr("api_key", &api_key)?;
        me.setattr("max_tokens", &max_tokens)?;
        // api.together.ai is an alias of the same endpoint.
        me.setattr("api_url", lit(py, API_URL))?;
        me.setattr("session", g(py, "requests")?.getattr("Session")?.call0()?)?;
        me.setattr("cli_agent", &cli_agent)?;
        me.setattr("model_info", or(model_info, || Ok(empty_dict(py)))?)?;
        // Native tool calling: OpenAI-format function tools — the model's
        // output contract. None only for mode="text" (plain prose).
        me.setattr("tools", or(tools, || Ok(none(py)))?)?;
        // Together documents tool_choice as auto|none|{function}; "required"
        // is undocumented. Start with "required" (the loop's contract) and
        // downgrade to "auto" for the rest of the session only once Together
        // proves it rejects "required" — see send_request.
        // self._tool_choice = self.model_info.get("tool_choice") or "required"
        let picked = get(&attr(me, "model_info")?, "tool_choice")?;
        me.setattr("_tool_choice", or(picked, || Ok(lit(py, "required")))?)?;
        Ok(())
    }

    #[pyo3(
        signature = (*args, **kwargs),
        text_signature = "($self, messages, model, annotated_screenshot_base64=None)"
    )]
    #[doc = "Send request to Together AI API"]
    fn send_request<'py>(
        slf: &Bound<'py, Self>,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Obj<'py>> {
        let py = slf.py();
        let me = slf.as_any();
        let params = ["messages", "model", "annotated_screenshot_base64"];
        let slots = bind("TogetherProvider.send_request", 1, args, kwargs, &params, 2)?;
        let mut slots = slots.into_iter();
        let mut next = || slots.next().flatten().unwrap_or_else(|| none(py));
        let messages = next();
        let model = next();
        let shot = next();

        // If screenshot is provided and NOT cli_agent, modify the user message to include the annotated image
        // if annotated_screenshot_base64 and not self.cli_agent and len(messages) > 1:
        let several = || -> PyResult<bool> {
            let count = g(py, "len")?.call1((&messages,))?;
            count.rich_compare(1, CompareOp::Gt)?.is_truthy()
        };
        if shot.is_truthy()? && !attr(me, "cli_agent")?.is_truthy()? && several()? {
            let user_message = messages.get_item(-1)?.get_item("content")?;
            // [{"type": "text", "text": user_message}] + [
            //     {"type": "image_url", "image_url": {"url": f"data:image/jpeg;base64,{shot}"}}
            //     for shot in screenshots(annotated_screenshot_base64)]
            let text = list1(dict(py, &[("type", &lit(py, "text")), ("text", &user_message)])?)?;
            let images = PyList::empty(py);
            let shots = g(py, "screenshots")?.call1((&shot,))?;
            for one in comprehension(&shots)? {
                let one = one?;
                let url = Fmt::new(py).s("data:image/jpeg;base64,").v(&one)?.done()?;
                let image_url = dict(py, &[("url", &url)])?;
                images.append(dict(py, &[("type", &lit(py, "image_url")), ("image_url", &image_url)])?)?;
            }
            let content = text.add(&images)?;
            messages.get_item(-1)?.set_item("content", content)?;
        }

        // The level of a model that thinks; one without it has no `effort`.
        let effort = {
            let model_info = attr(me, "model_info")?;
            g(py, "entry_value")?.call1((model_info, "effort", attr(me, "cli_agent")?))?
        };
        let has_level = effort.is_truthy()?;
        let off = effort.eq("none")?;
        let messages = with_thoughts(&messages, &model, has_level && !off)?;

        // headers = {"Authorization": f"Bearer {self.api_key}", "Content-Type": "application/json"}
        let auth = Fmt::new(py).s("Bearer ").v(&attr(me, "api_key")?)?.done()?;
        let headers = dict(py, &[("Authorization", &auth), ("Content-Type", &lit(py, "application/json"))])?;

        // Reasoning models bill their thinking as completion tokens; 4000
        // risks finish_reason "length" before the tool call is emitted.
        // Output cap. The handoff manager passes 10k (LLMManager.max_tokens);
        // everything else keeps this default.
        // "max_tokens": self.max_tokens or out_cap(self.cli_agent, 10000, self.model_info)
        let max_tokens = or(attr(me, "max_tokens")?, || {
            let out_cap = g(py, "out_cap")?;
            let cli_agent = attr(me, "cli_agent")?;
            let model_info = attr(me, "model_info")?;
            out_cap.call1((cli_agent, 10000, model_info))
        })?;
        let temperature = PyFloat::new(py, 0.2).into_any();
        let data = dict(
            py,
            &[
                ("model", &model),
                ("messages", &messages),
                ("temperature", &temperature),
                ("max_tokens", &max_tokens),
            ],
        )?;
        if has_level {
            data.del_item("temperature")?;
            // Off has a field of its own: Together takes an effort it does not
            // know without a word, and the model would think.
            if off {
                let enabled = PyBool::new(py, false).to_owned().into_any();
                data.set_item("reasoning", dict(py, &[("enabled", &enabled)])?)?;
            } else {
                data.set_item("reasoning_effort", &effort)?;
            }
        }
        let clear_thinking = get(&attr(me, "model_info")?, "clear_thinking")?;
        if !clear_thinking.is_none() {
            data.set_item("chat_template_kwargs", dict(py, &[("clear_thinking", &clear_thinking)])?)?;
        }

        // No tools (mode="text") -> plain text: omit the tool params entirely.
        if attr(me, "tools")?.is_truthy()? {
            data.set_item("tools", attr(me, "tools")?)?;
            // "required" - every turn must call at least one tool; a text-only
            // turn is never a valid step (even termination is the `exit`
            // tool). Canonical rationale: see openrouter/service.py.
            // data["tool_choice"] = self._tool_choice
            data.set_item("tool_choice", attr(me, "_tool_choice")?)?;
        }

        let tried = (|| -> PyResult<Obj<'py>> {
            // self.session.post(self.api_url, json=data, headers=headers,
            //                   timeout=http_timeout(self.cli_agent))
            let post = || -> PyResult<Obj<'py>> {
                let post = attr(me, "session")?.getattr("post")?;
                let url = attr(me, "api_url")?;
                let kw = PyDict::new(py);
                kw.set_item("json", &data)?;
                kw.set_item("headers", &headers)?;
                let http_timeout = g(py, "http_timeout")?;
                let timeout = http_timeout.call1((attr(me, "cli_agent")?,))?;
                kw.set_item("timeout", timeout)?;
                post.call((url,), Some(&kw))
            };
            let mut response = post()?;
            // if response.status_code == 400 and self.tools and self._tool_choice == "required":
            if response.getattr("status_code")?.rich_compare(400, CompareOp::Eq)?.is_truthy()?
                && attr(me, "tools")?.is_truthy()?
                && attr(me, "_tool_choice")?.rich_compare("required", CompareOp::Eq)?.is_truthy()?
            {
                // Retry once with "auto". Remember it ONLY if that works — an
                // unrelated 400 falls through and raises with its own body.
                // The agent loop repairs the odd text-only turn ("no tool
                // called"), so "auto" degrades gracefully.
                data.set_item("tool_choice", "auto")?;
                let retry = post()?;
                if retry.getattr("ok")?.is_truthy()? {
                    me.setattr("_tool_choice", "auto")?;
                    response = retry;
                }
            }
            response.call_method0("raise_for_status")?;
            let result = response.call_method0("json")?;
            if attr(me, "tools")?.is_truthy()? {
                let reply = g(py, "_normalize_tool_response")?.call1((&result,))?;
                if has_level {
                    keep_thought(&result, &reply, &model)?;
                }
                return Ok(reply);
            }
            Ok(result)
        })();
        match tried {
            Ok(result) => Ok(result),
            Err(e) => {
                // except requests.exceptions.RequestException as e:
                let _handling = Handling::new(py, &e);
                let kinds = (|| g(py, "requests")?.getattr("exceptions")?.getattr("RequestException"))()
                    .map_err(|raised| now(py, raised))?;
                if !caught(py, &e, &kinds)? {
                    return Err(e);
                }
                let error = e.value(py).clone().into_any();
                let made = (|| -> PyResult<Obj<'py>> {
                    // error_msg = f"Together API request failed: {str(e)}"
                    let text = g(py, "str")?.call1((&error,))?;
                    let mut error_msg = Fmt::new(py).s("Together API request failed: ").v(&text)?.done()?;
                    // if hasattr(e, 'response') and e.response is not None:
                    if g(py, "hasattr")?.call1((&error, "response"))?.is_truthy()? && !error.getattr("response")?.is_none() {
                        // error_msg += f"\nResponse: {e.response.text}"
                        let text = error.getattr("response")?.getattr("text")?;
                        error_msg = error_msg.add(Fmt::new(py).s("\nResponse: ").v(&text)?.done()?)?;
                    }
                    Ok(error_msg)
                })();
                let error_msg = made.map_err(|raised| now(py, raised))?;
                Err(now(py, throw(py, "Exception", || Ok(error_msg))))
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The thoughts of a model that thinks
// ---------------------------------------------------------------------------

/// The messages to send, each one a copy. A turn's `provider_meta` comes off,
/// and what this same model thought on it goes back as `reasoning_content`:
/// GLM wants it back as it was given (Together's page on it). With `every_turn`
/// a turn that has none, one of another model, gets an empty one: DeepSeek's
/// own API answers 400 without.
fn with_thoughts<'py>(messages: &Obj<'py>, model: &Obj<'py>, every_turn: bool) -> PyResult<Obj<'py>> {
    let py = messages.py();
    let sent = PyList::empty(py);
    for message in messages.try_iter()? {
        let message = message?.call_method0("copy")?;
        let meta = message.call_method1("pop", ("provider_meta", py.None()))?;
        if get(&message, "role")?.eq("assistant")? {
            let own = meta.is_truthy()? && get(&meta, "provider")?.eq("together")? && get(&meta, "model")?.eq(model)?;
            if own {
                message.set_item("reasoning_content", meta.get_item("reasoning_content")?)?;
            } else if every_turn {
                message.set_item("reasoning_content", "")?;
            }
        }
        sent.append(message)?;
    }
    Ok(sent.into_any())
}

/// What the model thought, kept on the reply as `provider_meta`: the loop
/// stores it with the step, and it goes back on that turn (with_thoughts).
fn keep_thought<'py>(result: &Obj<'py>, reply: &Obj<'py>, model: &Obj<'py>) -> PyResult<()> {
    let py = result.py();
    let choices = or(get(result, "choices")?, || list1(empty_dict(py)))?;
    let message = or(get(&choices.get_item(0)?, "message")?, || Ok(empty_dict(py)))?;
    let thought = or(get(&message, "reasoning_content")?, || get(&message, "reasoning"))?;
    if thought.is_truthy()? {
        let meta = dict(py, &[("provider", &lit(py, "together")), ("model", model), ("reasoning_content", &thought)])?;
        reply.get_item("choices")?.get_item(0)?.get_item("message")?.set_item("provider_meta", meta)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// The function
// ---------------------------------------------------------------------------

#[pyfunction]
#[pyo3(name = "_normalize_tool_response")]
#[doc = "Normalize an OpenAI-format tool-call response: keep the usual\n\
choices/message shape but replace tool_calls with\n\
[{\"id\", \"name\", \"arguments\": dict}] (arguments JSON-decoded). The `id` is\n\
echoed back by the loop so each tool result matches its call."]
fn normalize_tool_response<'py>(result: Obj<'py>) -> PyResult<Obj<'py>> {
    let py = result.py();
    // message = ((result.get("choices") or [{}])[0].get("message")) or {}
    let choices = or(get(&result, "choices")?, || list1(empty_dict(py)))?;
    let message = or(get(&choices.get_item(0)?, "message")?, || Ok(empty_dict(py)))?;
    let calls = PyList::empty(py);
    // for i, tc in enumerate(message.get("tool_calls") or []):
    let enumerate = g(py, "enumerate")?;
    let listed = or(get(&message, "tool_calls")?, || Ok(PyList::empty(py).into_any()))?;
    for pair in enumerate.call1((listed,))?.try_iter()? {
        let (i, tc) = unpack2(&pair?)?;
        // fn = (tc or {}).get("function") or {}
        let call = or(get(&or(tc.clone(), || Ok(empty_dict(py)))?, "function")?, || Ok(empty_dict(py)))?;
        let raw_args = get(&call, "arguments")?;
        let args = if isinstance(&raw_args, "dict")? {
            raw_args
        } else {
            // try: args = json.loads(raw_args or "{}")
            // except Exception: args = {}
            match (|| g(py, "json")?.getattr("loads")?.call1((or(raw_args, || Ok(lit(py, "{}")))?,)))() {
                Ok(parsed) => parsed,
                Err(e) => except_exception(py, e, |_| Ok(empty_dict(py)))?,
            }
        };
        let args = if isinstance(&args, "dict")? { args } else { empty_dict(py) };
        // calls.append({
        //     "id": str((tc or {}).get("id") or "") or f"call_{i}",
        //     "name": fn.get("name") or "",
        //     "arguments": args,
        // })
        let to_str = g(py, "str")?;
        let raw_id = or(get(&or(tc, || Ok(empty_dict(py)))?, "id")?, || Ok(lit(py, "")))?;
        let id = or(to_str.call1((raw_id,))?, || Fmt::new(py).s("call_").v(&i)?.done())?;
        let name = or(get(&call, "name")?, || Ok(lit(py, "")))?;
        calls.append(dict(py, &[("id", &id), ("name", &name), ("arguments", &args)])?)?;
    }
    // {"choices": [{"message": {"content": message.get("content") or "", "tool_calls": calls}}],
    //  "usage": result.get("usage", {})}
    let content = or(get(&message, "content")?, || Ok(lit(py, "")))?;
    let reply = dict(py, &[("content", &content), ("tool_calls", calls.as_any())])?;
    let choices = list1(dict(py, &[("message", &reply)])?)?;
    let usage = get_or(&result, "usage", empty_dict(py))?;
    dict(py, &[("choices", &choices), ("usage", &usage)])
}

// ---------------------------------------------------------------------------
// service.py's lines, run once the loader bound its imports
// ---------------------------------------------------------------------------

/// `key = value` at the top of service.py: the module's own dict takes it.
fn store<'py>(m: &Bound<'py, PyModule>, key: &str, value: impl IntoPyObject<'py>) -> PyResult<()> {
    m.dict().set_item(PyString::intern(m.py(), key), value)
}

/// Runs the lines of service.py after its import lines, in their order, and
/// binds what each one makes on the module. The loader calls it once, right
/// after it binds the imported names, and then deletes it.
#[pyfunction]
#[pyo3(pass_module, name = "_build")]
fn build(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = m.py();
    // class TogetherProvider:
    store(m, "TogetherProvider", py.get_type::<TogetherProvider>())?;
    store(m, "_normalize_tool_response", wrap_pyfunction!(normalize_tool_response, m)?)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Its part of the module
// ---------------------------------------------------------------------------

/// Fills the module that takes service.py's place with _build, which the
/// loader calls once it has bound the import lines' names (see the top of
/// this file), and makes the class look like the one service.py made: its
/// docstring and, from Python 3.13, what the class statement gave it.
/// service.py had no docstring, so neither has the module.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = m.py();
    let python_name = m.name()?;
    m.add_function(wrap_pyfunction!(build, m)?)?;
    let class = py.get_type::<TogetherProvider>();
    as_python_class(&class, &python_name)?;
    class.setattr("__doc__", CLASS_DOC)?;
    if py.version_info() >= (3, 13) {
        class.setattr("__firstlineno__", CLASS_LINE)?;
        class.setattr("__static_attributes__", names(py, &STATIC_ATTRIBUTES)?)?;
    }
    let _ = MODULE.set(py, m.clone().unbind());
    Ok(())
}
