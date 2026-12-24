//! searchapi_search.rs: web search through SearchApi's Google engine.

use pyo3::exceptions::{PyException, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyString;
use serde_json::{json, Value};

use super::service::{fill, import_from, key_or_env, kwargs, search_error, str_of};

const SEARCH_URL: &str = "https://www.searchapi.io/api/v1/search";
/// The longest query, counted as it stands in the address: SearchApi answers
/// HTTP 414 to an address over about 8,000 characters.
const MAX_ENCODED_QUERY: usize = 6000;
const MAX_RESULTS: usize = 10;
/// What SearchApi says, with HTTP 200, when Google found nothing.
const NO_RESULTS: &str = "Google didn't return any results.";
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
    let url = result.get("link")?.as_str()?.trim();
    let lower = url.to_ascii_lowercase();
    let rest = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://"))?;
    let host = rest.chars().next().is_some_and(|c| c.is_ascii_alphanumeric() || c == '[');
    let whole = !url.chars().any(|c| c.is_whitespace() || c.is_control());
    (host && whole).then_some(url)
}

/// Google gives some results as a redirect of its own, which does not say
/// where it goes. The site is then only in the result's `domain`.
fn is_google_redirect(url: &str) -> bool {
    url.starts_with("https://www.google.com/goto?") || url.starts_with("https://google.com/goto?")
}

/// The query, cut where its percent-encoded form gets too long.
fn bounded_query(query: &str) -> String {
    let mut encoded = 0;
    query
        .chars()
        .take_while(|c| {
            encoded += if c.is_ascii_alphanumeric() || *c == ' ' { 1 } else { 3 * c.len_utf8() };
            encoded <= MAX_ENCODED_QUERY
        })
        .collect()
}

/// Format a SearchApi payload into readable Markdown for the agent's `web`
/// tool output: one source per result, its snippet under it. An answer that
/// is not a finished search is an error, never "no results".
fn format_response(payload: &Value) -> Result<String, &'static str> {
    const NONE_FOUND: &str = "No web results found.";
    let status = payload.pointer("/search_metadata/status").and_then(Value::as_str);
    let error = payload.get("error").and_then(Value::as_str);
    if error == Some(NO_RESULTS) && status == Some("Success") {
        return Ok(NONE_FOUND.to_owned());
    }
    if payload.get("error").is_some() || status.is_some_and(|s| s != "Success") {
        return Err("SearchApi answered HTTP 200, but the search failed");
    }
    let results = match payload.get("organic_results") {
        Some(Value::Array(results)) => results,
        // A page with nothing on it can come without the list.
        None if status == Some("Success") => return Ok(NONE_FOUND.to_owned()),
        _ => return Err("SearchApi answered HTTP 200 without a list of results"),
    };

    let mut lines = Vec::new();
    for result in results {
        let Some(url) = web_url(result) else { continue };
        let site = if is_google_redirect(url) { non_empty_line(result, "domain") } else { None };
        let mut line = match (non_empty_line(result, "title"), site) {
            (Some(title), Some(site)) => format!("- [{title} ({site})]({url})"),
            (Some(name), None) | (None, Some(name)) => format!("- [{name}]({url})"),
            (None, None) => format!("- {url}"),
        };
        if let Some(text) = non_empty_line(result, "snippet") {
            line.push_str(&format!("\n  {text}"));
        }
        lines.push(line);
        if lines.len() == MAX_RESULTS {
            break;
        }
    }

    if !lines.is_empty() {
        Ok(format!("## Sources\n{}", lines.join("\n")))
    } else if results.is_empty() {
        Ok(NONE_FOUND.to_owned())
    } else {
        Err("SearchApi's results have no address the agent can open")
    }
}

/// Perform web search using SearchApi (`GET /api/v1/search`, Google engine).
/// `api_key`: explicit key when called directly, or None to read `SEARCHAPI_API_KEY`.
pub fn web_search<'py>(
    py: Python<'py>,
    query: &Bound<'py, PyAny>,
    api_key: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    search_error(py, (|| {
        let requests = py.import("requests")?;
        let timeout = import_from(py, "AutoCua.llm_provider", "LLM_HTTP_TIMEOUT")?;

        let key = key_or_env(py, api_key, "SEARCHAPI_API_KEY")?;
        let key_str = if key.is_none() {
            String::new()
        } else {
            str_of(&key)?.extract::<String>()?
        };
        let key_trimmed = key_str.trim();
        if key_trimmed.is_empty() {
            return Err(PyValueError::new_err("SEARCHAPI_API_KEY is not set"));
        }
        // A key that cannot stand in a header makes requests refuse it with
        // an error that quotes the whole key, and that error goes back to the
        // model, so it is refused here with words that do not show it.
        if !key_trimmed.chars().all(|c| c.is_ascii_graphic()) {
            return Err(PyValueError::new_err(
                "SEARCHAPI_API_KEY has a space, a line break or a non-ASCII character inside it: save the key again",
            ));
        }

        let raw_query: String = str_of(query)?.extract()?;
        let trimmed_query = raw_query.trim();
        if trimmed_query.is_empty() {
            return Err(PyValueError::new_err("Search query is empty"));
        }

        let request = kwargs(py, json!({
            "headers": {
                "Authorization": null,
                "Accept": "application/json"
            },
            "params": {
                "engine": "google",
                "q": null
            }
        }))?;
        let request_any = request.as_any();
        request_any
            .get_item("headers")?
            .set_item("Authorization", fill(py, "Bearer {}", (key_trimmed,))?)?;
        request_any.get_item("params")?.set_item("q", bounded_query(trimmed_query))?;
        request.set_item("timeout", timeout)?;

        let sent = (|| {
            let response = requests.call_method("get", (SEARCH_URL,), Some(&request))?;
            let status: u16 = response.getattr("status_code")?.extract()?;
            if status != 200 {
                return Err(PyException::new_err(format!("SearchApi answered HTTP {status}")));
            }

            let body: String = response.getattr("text")?.extract()?;
            let payload: Value = serde_json::from_str(&body)
                .map_err(|e| PyValueError::new_err(format!("Invalid JSON response from SearchApi: {e}")))?;
            let text = format_response(&payload).map_err(PyException::new_err)?;
            Ok(PyString::new(py, &text).into_any())
        })();
        // An error that quotes the key goes on to the model without it.
        match sent {
            Err(e) if e.is_instance_of::<PyException>(py) => {
                let text = e.value(py).str()?.to_string_lossy().into_owned();
                if text.contains(key_trimmed) {
                    Err(PyException::new_err(text.replace(key_trimmed, KEY_HIDDEN)))
                } else {
                    Err(e)
                }
            }
            other => other,
        }
    })())
}
