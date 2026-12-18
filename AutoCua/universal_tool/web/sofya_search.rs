//! sofya_search.rs: web search through Sofya's Search API.

use pyo3::exceptions::{PyException, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyString;
use serde_json::{json, Value};

use super::service::{fill, import_from, key_or_env, kwargs, search_error, str_of};

const SEARCH_URL: &str = "https://sofya.co/v1/search";
const MAX_QUERY_CHARS: usize = 2048;
const MAX_RESULTS: u8 = 10;
/// What stands where the key was, in an error that quoted it.
const KEY_HIDDEN: &str = "[key hidden]";

/// The text on one line: each run of spaces and line breaks is one space.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn non_empty_line(obj: &Value, key: &str) -> Option<String> {
    obj.get(key).and_then(Value::as_str).map(one_line).filter(|s| !s.is_empty())
}

/// A result's address when it is an absolute http(s) one, with `//` and a
/// host after the scheme. Anything else (a relative path, `javascript:`,
/// `https:example.com/x`) is not a page the agent can open.
fn web_url(result: &Value) -> Option<&str> {
    let url = result.get("url")?.as_str()?.trim();
    let lower = url.to_ascii_lowercase();
    let rest = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://"))?;
    let host = rest.chars().next().is_some_and(|c| c.is_ascii_alphanumeric() || c == '[');
    let whole = !url.chars().any(|c| c.is_whitespace() || c.is_control());
    (host && whole).then_some(url)
}

/// Format a Sofya `/v1/search` JSON payload into readable Markdown for the
/// agent's `web` tool output: one source per result, its snippet under it.
pub(crate) fn format_response(payload: &Value) -> String {
    let mut lines = Vec::new();
    for result in payload.get("results").and_then(Value::as_array).into_iter().flatten() {
        let Some(url) = web_url(result) else { continue };
        let mut line = match non_empty_line(result, "title") {
            Some(title) => format!("- [{title}]({url})"),
            None => format!("- {url}"),
        };
        if let Some(published) = non_empty_line(result, "published_date") {
            line.push_str(&format!(" (published {published})"));
        }
        let snippet = non_empty_line(result, "description").or_else(|| non_empty_line(result, "content"));
        if let Some(text) = snippet {
            line.push_str(&format!("\n  {text}"));
        }
        lines.push(line);
    }

    if lines.is_empty() {
        "No web results found.".to_owned()
    } else {
        format!("## Sources\n{}", lines.join("\n"))
    }
}

/// The words of a Sofya error body, `{"detail": ..., "error": ...}`, where
/// `detail` is a sentence or, for a refused request (422), a list of
/// `{loc, msg}`. None when the body is not one.
pub(crate) fn error_message(status: u16, body: &str) -> Option<String> {
    let parsed: Value = serde_json::from_str(body).ok()?;
    let detail = match parsed.get("detail")? {
        Value::String(text) => one_line(text),
        Value::Array(items) => {
            let parts: Vec<String> = items
                .iter()
                .filter_map(|item| {
                    let msg = non_empty_line(item, "msg")?;
                    let field = item.get("loc").and_then(Value::as_array).and_then(|loc| loc.last()).and_then(Value::as_str);
                    Some(match field {
                        Some(field) => format!("{field}: {msg}"),
                        None => msg,
                    })
                })
                .collect();
            parts.join("; ")
        }
        _ => return None,
    };
    if detail.is_empty() {
        None
    } else {
        Some(format!("HTTP {status}: {detail}"))
    }
}

/// The text without the key, wherever it stood.
pub(crate) fn hide_key(text: &str, key: &str) -> String {
    text.replace(key, KEY_HIDDEN)
}

/// Perform web search using Sofya's Search API (`POST /v1/search`).
/// `api_key`: explicit key when called directly, or None to read `SOFYA_API_KEY`.
pub fn web_search<'py>(
    py: Python<'py>,
    query: &Bound<'py, PyAny>,
    api_key: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    search_error(py, (|| {
        let requests = py.import("requests")?;
        let timeout = import_from(py, "AutoCua.llm_provider", "LLM_HTTP_TIMEOUT")?;

        let key = key_or_env(py, api_key, "SOFYA_API_KEY")?;
        let key_str = if key.is_none() {
            String::new()
        } else {
            str_of(&key)?.extract::<String>()?
        };
        let key_trimmed = key_str.trim();
        if key_trimmed.is_empty() {
            return Err(PyValueError::new_err("SOFYA_API_KEY is not set"));
        }
        // A key has no space or line break in it. One pasted with a line
        // break inside makes requests refuse the header with an error that
        // quotes the whole key, and that error goes back to the model, so it
        // is refused here with words that do not show it.
        if key_trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(PyValueError::new_err(
                "SOFYA_API_KEY has a space or line break inside it: save the key again",
            ));
        }

        let raw_query: String = str_of(query)?.extract()?;
        let trimmed_query = raw_query.trim();
        if trimmed_query.is_empty() {
            return Err(PyValueError::new_err("Search query is empty"));
        }
        let bounded_query: String = trimmed_query.chars().take(MAX_QUERY_CHARS).collect();

        let request = kwargs(py, json!({
            "headers": {
                "Authorization": null,
                "Accept": "application/json"
            },
            "json": {
                "query": null,
                "max_results": MAX_RESULTS,
                "search_depth": "snippets"
            }
        }))?;
        let request_any = request.as_any();
        request_any
            .get_item("headers")?
            .set_item("Authorization", fill(py, "Bearer {}", (key_trimmed,))?)?;
        request_any.get_item("json")?.set_item("query", &bounded_query)?;
        request.set_item("timeout", timeout)?;

        let sent = (|| {
            let response = requests.call_method("post", (SEARCH_URL,), Some(&request))?;
            if !response.getattr("ok")?.is_truthy()? {
                let status: u16 = response.getattr("status_code")?.extract()?;
                let body: String = response.getattr("text")?.extract()?;
                if let Some(message) = error_message(status, &body) {
                    return Err(PyException::new_err(message));
                }
                response.call_method0("raise_for_status")?;
            }

            let body: String = response.getattr("text")?.extract()?;
            let payload: Value = serde_json::from_str(&body)
                .map_err(|e| PyValueError::new_err(format!("Invalid JSON response from Sofya: {e}")))?;
            Ok(PyString::new(py, &format_response(&payload)).into_any())
        })();
        // An error that quotes the key (a body that sends the request's
        // header back, say) goes on to the model without it.
        match sent {
            Err(e) if e.is_instance_of::<PyException>(py) => {
                let text = e.value(py).str()?.to_string_lossy().into_owned();
                if text.contains(key_trimmed) {
                    Err(PyException::new_err(hide_key(&text, key_trimmed)))
                } else {
                    Err(e)
                }
            }
            other => other,
        }
    })())
}
