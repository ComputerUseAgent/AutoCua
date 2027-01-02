//! Web search services for the `web` tool: every one of them, in this file.
//!
//! Together AI, Cerebras, Requesty, Xindu, AWS Bedrock, H Company, Inco and Ollama have no
//! web search of their own. Under them the `web` tool
//! (universal_tool/web/service.rs) uses the first service below whose key is
//! set, in the .env or in the app's Settings. With no key set nothing here
//! runs, and the headless browser agent does the search.
//!
//! TO ADD A SERVICE, add one block at the end of SERVICES. That is all: its
//! key row in Settings, the request, the reading of the answer and the errors
//! come from the block.

use pyo3::exceptions::PyException;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyString};
use serde_json::{json, Value};

use self::Method::{Get, Post};
use crate::universal_tool::web::service::{import_from, kwargs, search_error, str_of};

/// The services, in the order they are used.
const SERVICES: &[Service] = &[
    Service {
        name: "SpecStream",
        key: "SPECSTREAM_API_KEY",
        key_page: "https://specstream.ai/workspace/keys",
        url: "https://api.specstream.ai/v1/web-search",
        query: "q",
        fields: || json!({"passages": "true"}),
        read: read_specstream,
        ..BLANK
    },
    Service {
        name: "Sofya",
        key: "SOFYA_API_KEY",
        key_page: "https://sofya.co/dashboard",
        method: Post,
        url: "https://sofya.co/v1/search",
        query: "query",
        fields: || json!({"max_results": 10, "search_depth": "snippets"}),
        results: "results",
        title: "title",
        link: "url",
        text: &["description", "content"],
        date: "published_date",
        ..BLANK
    },
    Service {
        name: "SearchApi",
        key: "SEARCHAPI_API_KEY",
        key_page: "https://www.searchapi.io",
        url: "https://www.searchapi.io/api/v1/search",
        query: "q",
        fields: || json!({"engine": "google"}),
        results: "organic_results",
        title: "title",
        link: "link",
        text: &["snippet"],
        site: "domain",
        read: read_searchapi,
        ..BLANK
    },
    Service {
        name: "Context.dev",
        key: "CONTEXT_DEV_API_KEY",
        key_page: "https://www.context.dev/dashboard/api-keys",
        method: Post,
        url: "https://api.context.dev/v1/search",
        query: "query",
        max_query: 500,
        single_request: true,
        fields: || json!({"index": {"id": "web"}, "limit": MAX_RESULTS}),
        results: "results",
        title: "title",
        link: "url",
        text: &["description"],
        date: "published_at",
        read: read_contextdev,
        ..BLANK
    },
];

/// What a block says about its service. BLANK below has the usual value of
/// every line a block can leave out.
pub struct Service {
    /// Its name, as Settings shows it.
    name: &'static str,
    /// The name of its key in the .env, and the page where people get one.
    key: &'static str,
    key_page: &'static str,
    /// The header that carries the key, and what stands there before the key.
    key_header: (&'static str, &'static str),

    /// Get sends the fields in the address, Post sends them as JSON.
    method: Method,
    url: &'static str,
    /// The field with the search words, and the other fields to send.
    query: &'static str,
    max_query: usize,
    /// Do not replay a metered request on a redirect or after a failure.
    pub(crate) single_request: bool,
    fields: fn() -> Value,

    /// Where the list of results is in the answer ("web.results": in `web`).
    results: &'static str,
    /// What a result calls its title, its link, its text (the first of these
    /// it has), its date, and its site, for a link that hides where it goes.
    title: &'static str,
    link: &'static str,
    text: &'static [&'static str],
    date: &'static str,
    site: &'static str,

    /// What reads the answer. A service whose answer is more than a list of
    /// results has a reader of its own at the end of this file.
    read: fn(&Service, &Value) -> Result<String, String>,
}

enum Method {
    Get,
    Post,
}

const BLANK: Service = Service {
    name: "",
    key: "",
    key_page: "",
    key_header: ("Authorization", "Bearer "),
    method: Get,
    url: "",
    query: "",
    max_query: MAX_QUERY,
    single_request: false,
    fields: || json!({}),
    results: "",
    title: "",
    link: "",
    text: &[],
    date: "",
    site: "",
    read: read_list,
};

/// The most results the agent gets, and the longest query sent: characters,
/// and for Get also as it stands in the address, which servers refuse
/// (HTTP 414) from about 8,000.
const MAX_RESULTS: usize = 10;
const MAX_QUERY: usize = 2000;
const MAX_IN_ADDRESS: usize = 6000;

const NOTHING_FOUND: &str = "No web results found.";

/// The first service whose key is set, with the key: from the environment,
/// or from the .env that Settings writes, read again now. None when no key
/// is set. A .env that cannot be read counts as empty.
pub fn with_key(py: Python<'_>) -> PyResult<Option<(&'static Service, String)>> {
    let getenv = py.import("os")?.getattr("getenv")?;
    let saved = match import_from(py, "AutoCua", "read_env").and_then(|read_env| read_env.call0()) {
        Ok(saved) => saved,
        Err(e) if e.is_instance_of::<PyException>(py) => PyDict::new(py).into_any(),
        Err(e) => return Err(e),
    };
    for service in SERVICES {
        let mut key = getenv.call1((service.key,))?;
        if !key.is_truthy()? {
            key = saved.call_method1("get", (service.key,))?;
        }
        let key: Option<String> = key.extract()?;
        if let Some(key) = key.map(|key| key.trim().to_owned()).filter(|key| !key.is_empty()) {
            return Ok(Some((service, key)));
        }
    }
    Ok(None)
}

/// The services for Settings' key rows (ui/service.py): a list of
/// {id, name, key, key_page}.
#[pyfunction]
pub fn search_services(py: Python<'_>) -> PyResult<Bound<'_, PyAny>> {
    let rows: Vec<Value> = SERVICES
        .iter()
        .map(|s| json!({"id": s.id(), "name": s.name, "key": s.key, "key_page": s.key_page}))
        .collect();
    Ok(pythonize::pythonize(py, &rows)?)
}

impl Service {
    /// Its id in Settings: the name in small letters ("specstream").
    fn id(&self) -> String {
        self.name.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase()
    }

    /// One search: the results as text for the agent. The agent reads the
    /// errors too, so none of them shows the key.
    pub fn search<'py>(&self, py: Python<'py>, query: &Bound<'py, PyAny>, key: &str) -> PyResult<Bound<'py, PyAny>> {
        let answer = match self.ask(py, query, key) {
            Ok(text) => Ok(PyString::new(py, &text).into_any()),
            Err(e) => {
                let text = e.value(py).str()?.to_string_lossy().into_owned();
                let shows_key = e.is_instance_of::<PyException>(py) && text.contains(key);
                Err(if shows_key { error(text.replace(key, "[key hidden]")) } else { e })
            }
        };
        search_error(py, answer)
    }

    fn ask(&self, py: Python<'_>, query: &Bound<'_, PyAny>, key: &str) -> PyResult<String> {
        // requests refuses such a key with an error that quotes all of it.
        if !key.chars().all(|c| c.is_ascii_graphic()) {
            return Err(error(format!(
                "{} has a space, a line break or a non-ASCII character inside it: save the key again",
                self.key
            )));
        }
        let query: String = str_of(query)?.extract()?;
        let query = self.cut(query.trim());
        if query.is_empty() {
            return Err(error("Search query is empty".to_owned()));
        }

        let mut fields = (self.fields)();
        fields[self.query] = json!(query);
        let (method, place) = match self.method {
            Get => ("get", "params"),
            Post => ("post", "json"),
        };
        let (header, before_key) = self.key_header;
        let request = kwargs(py, json!({
            "headers": {header: format!("{before_key}{key}"), "Accept": "application/json"},
            place: fields
        }))?;
        request.set_item("timeout", import_from(py, "AutoCua.llm_provider", "LLM_HTTP_TIMEOUT")?)?;
        if self.single_request {
            request.set_item("allow_redirects", false)?;
        }

        let response = py.import("requests")?.call_method(method, (self.url,), Some(&request))?;
        let status: u16 = response.getattr("status_code")?.extract()?;
        if self.single_request && status != 200 {
            return Err(error(format!("{} answered HTTP {status}", self.name)));
        }
        let body: String = response.getattr("text")?.extract()?;
        if status != 200 {
            let words = error_words(&body).map(|words| format!(": {words}")).unwrap_or_default();
            return Err(error(format!("{} answered HTTP {status}{words}", self.name)));
        }
        let answer: Value = serde_json::from_str(&body)
            .map_err(|e| error(format!("Invalid JSON response from {}: {e}", self.name)))?;
        (self.read)(self, &answer).map_err(|problem| error(format!("{} {problem}", self.name)))
    }

    /// The query, cut where it gets too long (max_query, MAX_IN_ADDRESS).
    fn cut(&self, query: &str) -> String {
        let mut in_address = 0;
        query
            .chars()
            .take(self.max_query)
            .take_while(|c| {
                in_address += if c.is_ascii_alphanumeric() || *c == ' ' { 1 } else { 3 * c.len_utf8() };
                matches!(self.method, Post) || in_address <= MAX_IN_ADDRESS
            })
            .collect()
    }
}

fn error(text: String) -> PyErr {
    PyException::new_err(text)
}

/// What went wrong in the service's own words: the usual places for them in
/// an error's JSON. `detail` can be a list with one `{loc, msg}` a field.
fn error_words(body: &str) -> Option<String> {
    let answer: Value = serde_json::from_str(body).ok()?;
    let said = ["error.message", "detail", "error", "message"].iter().find_map(|place| at(&answer, place))?;
    let words = match said {
        Value::Array(list) => {
            let one = |item: &Value| {
                let field = at(item, "loc").and_then(Value::as_array).and_then(|loc| loc.last()).and_then(Value::as_str);
                let text = line(item, "msg")?;
                Some(field.map_or(text.clone(), |field| format!("{field}: {text}")))
            };
            list.iter().filter_map(one).collect::<Vec<_>>().join("; ")
        }
        said => one_line(said.as_str()?),
    };
    (!words.is_empty()).then_some(words)
}

/// The usual answer, a list of results: one source each, its text under it.
fn read_list(service: &Service, answer: &Value) -> Result<String, String> {
    let results = match at(answer, service.results) {
        Some(Value::Array(results)) => results.as_slice(),
        None => &[],
        Some(_) => return Err("answered without a list of results".to_owned()),
    };
    let mut lines = Vec::new();
    for result in results {
        let Some(link) = web_link(result, service.link) else { continue };
        let site = if is_google_redirect(link) { line(result, service.site) } else { None };
        let mut source = match (line(result, service.title), site) {
            (Some(title), Some(site)) => format!("- [{title} ({site})]({link})"),
            (Some(name), None) | (None, Some(name)) => format!("- [{name}]({link})"),
            (None, None) => format!("- {link}"),
        };
        if let Some(date) = line(result, service.date) {
            source.push_str(&format!(" (published {date})"));
        }
        if let Some(text) = service.text.iter().find_map(|field| line(result, field)) {
            source.push_str(&format!("\n  {text}"));
        }
        lines.push(source);
        if lines.len() == MAX_RESULTS {
            break;
        }
    }
    if !lines.is_empty() {
        Ok(format!("## Sources\n{}", lines.join("\n")))
    } else if results.is_empty() {
        Ok(NOTHING_FOUND.to_owned())
    } else {
        Err("gave no result with an address the agent can open".to_owned())
    }
}

/// The value at a place in the answer: "web.results" is `results` in `web`.
fn at<'a>(answer: &'a Value, place: &str) -> Option<&'a Value> {
    place.split('.').try_fold(answer, |value, name| value.get(name))
}

/// The text in a field, without the space around it. None when it is empty.
fn text<'a>(result: &'a Value, field: &str) -> Option<&'a str> {
    at(result, field).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty())
}

/// The same on one line: each run of spaces and line breaks is one space.
fn line(result: &Value, field: &str) -> Option<String> {
    text(result, field).map(one_line)
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A result's link when it is a whole http(s) address. Anything else (`/a`,
/// `javascript:`, `https:example.com`) is not a page the agent can open.
fn web_link<'a>(result: &'a Value, field: &str) -> Option<&'a str> {
    let link = text(result, field)?;
    let small = link.to_ascii_lowercase();
    let host = small.strip_prefix("https://").or_else(|| small.strip_prefix("http://"))?;
    let named = host.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '[');
    let whole = !link.contains(|c: char| c.is_whitespace() || c.is_control());
    (named && whole).then_some(link)
}

/// Google gives some results as a link of its own that hides where it goes.
fn is_google_redirect(link: &str) -> bool {
    link.starts_with("https://www.google.com/goto?") || link.starts_with("https://google.com/goto?")
}

// Readers of their own.

/// Context.dev returns an empty list for no hits, never a missing list.
fn read_contextdev(service: &Service, answer: &Value) -> Result<String, String> {
    if answer.get("error").is_some_and(|e| !e.is_null()) || at(answer, service.results).is_none() {
        return Err("answered HTTP 200, but the search failed".to_owned());
    }
    read_list(service, answer)
}

/// SearchApi: `search_metadata.status` says whether the search finished, and
/// `error` can say that Google found nothing. A search that did not finish is
/// an error, never "nothing found".
fn read_searchapi(service: &Service, answer: &Value) -> Result<String, String> {
    let status = text(answer, "search_metadata.status");
    let finished = status == Some("Success");
    match at(answer, "error") {
        Some(said) if finished && said == "Google didn't return any results." => Ok(NOTHING_FOUND.to_owned()),
        None if finished || (status.is_none() && at(answer, service.results).is_some()) => read_list(service, answer),
        _ => Err("answered HTTP 200, but the search failed".to_owned()),
    }
}

/// SpecStream: an answer, rows of facts, passages and sources, each when the
/// search gave some.
fn read_specstream(_: &Service, payload: &Value) -> Result<String, String> {
    let data = payload.get("data").unwrap_or(payload);
    let list = |name: &str| data.get(name).and_then(Value::as_array).into_iter().flatten();
    let mut sections: Vec<String> = Vec::new();
    let mut add = |head: &str, parts: Vec<String>, between: &str| {
        if !parts.is_empty() {
            sections.push(format!("{head}\n{}", parts.join(between)));
        }
    };

    let mut answer = Vec::new();
    if let Some(said) = data.get("answer") {
        answer.extend(text(said, "value").map(str::to_owned));
        answer.extend(text(said, "page").map(|page| format!("Source: {page}")));
        for part in said.get("parts").and_then(Value::as_array).into_iter().flatten() {
            if let (Some(question), Some(value)) = (text(part, "question"), text(part, "value")) {
                let page = text(part, "page").map(|page| format!(" ({page})")).unwrap_or_default();
                answer.push(format!("- {question}: {value}{page}"));
            }
        }
    }
    add("## Answer", answer, "\n");

    let mut rows = Vec::new();
    for row in list("rows") {
        let mut item = match (text(row, "name"), text(row, "page")) {
            (Some(name), Some(page)) => format!("- {name} ({page})"),
            (Some(one), None) | (None, Some(one)) => format!("- {one}"),
            (None, None) => continue,
        };
        if let Some(snippet) = text(row, "snippet") {
            item.push_str(&format!("\n  {snippet}"));
        }
        for (name, value) in row.get("fields").and_then(Value::as_object).into_iter().flatten() {
            if let Some(value) = plain(value) {
                item.push_str(&format!("\n  - {name}: {value}"));
            }
        }
        rows.push(item);
    }
    add("## Results", rows, "\n");

    let mut passages = Vec::new();
    for passage in list("passages") {
        let Some(body) = ["text", "passage", "content", "excerpt"].iter().find_map(|field| text(passage, field)) else {
            continue;
        };
        passages.push(match (text(passage, "title"), text(passage, "url")) {
            (Some(title), Some(url)) => format!("### {title}\nURL: {url}\n{body}"),
            (Some(one), None) | (None, Some(one)) => format!("### {one}\n{body}"),
            (None, None) => body.to_owned(),
        });
    }
    // A source's long excerpt repeats what the passages already say.
    let details: &[&str] = if passages.is_empty() { &["excerpt", "snippet"] } else { &["snippet"] };
    add("## Passages", passages, "\n\n");

    let mut sources = Vec::new();
    for source in list("sources") {
        let mut item = match (text(source, "title"), text(source, "url")) {
            (Some(title), Some(url)) => format!("- [{title}]({url})"),
            (Some(one), None) | (None, Some(one)) => format!("- {one}"),
            (None, None) => continue,
        };
        let dates: Vec<String> = ["published", "modified"]
            .iter()
            .filter_map(|name| text(source, name).map(|date| format!("{name} {date}")))
            .collect();
        if !dates.is_empty() {
            item.push_str(&format!(" ({})", dates.join(", ")));
        }
        if let Some(detail) = details.iter().find_map(|field| text(source, field)) {
            item.push_str(&format!("\n  {detail}"));
        }
        sources.push(item);
    }
    add("## Sources", sources, "\n");

    Ok(if sections.is_empty() { NOTHING_FOUND.to_owned() } else { sections.join("\n\n") })
}

/// A SpecStream fact as text: a value, the `value` of an object, or a list.
fn plain(value: &Value) -> Option<String> {
    match value {
        Value::Null => None,
        Value::String(said) => Some(said.trim().to_owned()).filter(|said| !said.is_empty()),
        Value::Object(fact) => fact.get("value").and_then(plain),
        Value::Array(facts) => {
            let facts: Vec<String> = facts.iter().filter_map(plain).collect();
            (!facts.is_empty()).then(|| facts.join(", "))
        }
        other => Some(other.to_string()),
    }
}
