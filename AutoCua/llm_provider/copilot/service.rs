//! service: the GitHub Copilot provider (CopilotProvider), for a person who has
//! GitHub Copilot.
//!
//! It needs GitHub's own program, `copilot` (the Copilot CLI), installed and
//! signed in once (`copilot login`). AutoCua asks that program one thing per
//! model: where Copilot is, and what a request there has to carry
//! (session.provider.getEndpoint, from GitHub's Copilot SDK; look_up below).
//! Then it sends its own requests straight there, with its own prompt, tools and
//! screenshot. The program's own agent never runs. GitHub marks that question
//! as experimental: it may change or go with an update of the program.
//!
//! What Copilot speaks is up to the model: Anthropic's Messages for Claude, the
//! Responses endpoint for GPT, chat completions for Gemini and Grok. AutoCua
//! speaks all three already, so that code makes the request and reads the answer
//! (../anthropic, ../responses.rs, ../requesty), and the provider here stands
//! where that code has its HTTP session: `post` changes what Copilot takes
//! differently (Endpoint::shape) and sends it.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use pyo3::exceptions::{PyException, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyTuple};
use serde_json::{json, Value};

use super::available;
use crate::computer::as_python_class;

type Obj<'py> = Bound<'py, PyAny>;

/// How every error of a request starts.
const FAILED: &str = "GitHub Copilot request failed";

/// The longest wait for the program's answers about a model. It takes 3 seconds
/// at most here, but its first start after an install may take longer.
const WAIT: Duration = Duration::from_secs(60);

/// GitHub's own line to install the program.
const INSTALL: &str =
    if cfg!(windows) { "winget install GitHub.Copilot" } else { "curl -fsSL https://gh.io/copilot-install | bash" };

/// The thinking levels, from none to the most.
const LEVELS: [&str; 7] = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];

// ---------------------------------------------------------------------------
// GitHub's program
// ---------------------------------------------------------------------------

/// Where the program is: COPILOT_CLI_PATH (GitHub's SDK reads it too), the
/// PATH, or where its installers put it, since an app started with a click has
/// only a short PATH.
pub(super) fn find(py: Python<'_>) -> PyResult<PathBuf> {
    if let Some(path) = std::env::var_os("COPILOT_CLI_PATH").filter(|path| !path.is_empty()) {
        return Ok(path.into());
    }
    if let Some(path) = py.import("shutil")?.call_method1("which", ("copilot",))?.extract::<Option<PathBuf>>()? {
        return Ok(path);
    }
    let own = std::env::home_dir().unwrap_or_default().join(".local/bin");
    let places = ["/opt/homebrew/bin".into(), "/usr/local/bin".into(), own];
    places.iter().map(|folder| folder.join("copilot")).find(|path| path.is_file()).ok_or_else(|| {
        PyValueError::new_err(format!(
            "GitHub Copilot needs GitHub's own program, `copilot`, and it is not installed. In a terminal: {INSTALL}\n\
             Then sign in once: copilot login"
        ))
    })
}

/// The program, running without a window or a chat: it takes questions on its
/// input and answers on its output (JSON-RPC, each message behind a
/// Content-Length line).
pub(super) struct Program {
    path: PathBuf,
    /// An empty folder of its own to work in, so it reads no project's settings.
    folder: PathBuf,
    child: Option<Child>,
    input: Option<ChildStdin>,
    output: Receiver<Value>,
    /// What it writes about errors, line by line.
    errors: Receiver<String>,
    asked: u64,
    /// When it was started, and the longest wait for all its answers.
    started: Instant,
    wait: Duration,
}

impl Program {
    pub(super) fn start(path: &Path, token: &str, wait: Duration) -> PyResult<Self> {
        let started = Instant::now();
        let error = |e: std::io::Error| PyException::new_err(format!("{} does not start: {e}", path.display()));
        let mut command = Command::new(path);
        command.args(["--server", "--stdio", "--no-auto-update", "--disable-builtin-mcps"]);
        // getEndpoint answers only with this switch on.
        command.env("COPILOT_ALLOW_GET_PROVIDER_ENDPOINT", "true");
        if !token.is_empty() {
            command.args(["--auth-token-env", "COPILOT_SDK_AUTH_TOKEN", "--no-auto-login"]);
            command.env("COPILOT_SDK_AUTH_TOKEN", token);
        }
        // From npm it is a script that needs `node`, which sits in the same folder.
        let folders = std::env::var_os("PATH").unwrap_or_default();
        let folders = path.parent().map(Path::to_path_buf).into_iter().chain(std::env::split_paths(&folders));
        if let Ok(folders) = std::env::join_paths(folders) {
            command.env("PATH", folders);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let now = SystemTime::UNIX_EPOCH.elapsed().unwrap_or_default().as_nanos();
        let folder = std::env::temp_dir().join(format!("autocua-copilot-{}-{now}", std::process::id()));
        std::fs::create_dir(&folder).map_err(error)?;
        let (sender, output) = channel();
        let (said, errors) = channel();
        let path = path.to_path_buf();
        let mut program =
            Program { path, folder, child: None, input: None, output, errors, asked: 0, started, wait };
        let mut child =
            command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(error)?;
        program.input = child.stdin.take();
        if let Some(out) = child.stdout.take() {
            std::thread::spawn(move || read(BufReader::new(out), &sender));
        }
        if let Some(out) = child.stderr.take() {
            std::thread::spawn(move || {
                let lines = BufReader::new(out).split(b'\n').map_while(Result::ok);
                lines.map(|line| String::from_utf8_lossy(&line).into_owned()).try_for_each(|line| said.send(line))
            });
        }
        program.child = Some(child);
        Ok(program)
    }

    /// One question, and its answer.
    pub(super) fn ask(&mut self, method: &str, params: Value) -> PyResult<Value> {
        self.asked += 1;
        let id = self.asked;
        self.write(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        while self.started.elapsed() < self.wait {
            let mut message = match self.output.recv_timeout(Duration::from_millis(100)) {
                Ok(message) => message,
                Err(RecvTimeoutError::Timeout) => {
                    // A Ctrl+C ends the wait.
                    Python::attach(|py| py.check_signals())?;
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(self.gone("it ended without an answer"));
                }
            };
            if !message["method"].is_null() {
                // Its news is not read, and a question of its own gets a no.
                if !message["id"].is_null() {
                    let no = json!({"code": -32601, "message": "AutoCua does not do this"});
                    self.write(&json!({"jsonrpc": "2.0", "id": message["id"], "error": no}));
                }
            } else if message["id"] == id {
                return match message["error"]["message"].as_str() {
                    // GitHub's no comes with all its response headers: left out.
                    Some(error) => Err(self.error(error.split(",\"headers\":").next().unwrap_or(error))),
                    None => Ok(message["result"].take()),
                };
            }
        }
        // It hangs, and would not end with its input either (drop, below).
        Err(self.gone(&format!("no answer to {method} in {} seconds", self.wait.as_secs())))
    }

    /// Sends a message. When the program is gone, `ask` finds its output closed.
    fn write(&mut self, message: &Value) {
        if let Some(input) = &mut self.input {
            let body = message.to_string();
            let _ = write!(input, "Content-Length: {}\r\n\r\n{body}", body.len()).and_then(|()| input.flush());
        }
    }

    /// No more answers will come: it is ended, and what it wrote about errors
    /// goes into the message.
    fn gone(&mut self, what: &str) -> PyErr {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
        }
        // Its last lines may still be on their way.
        std::thread::sleep(Duration::from_millis(200));
        let said: Vec<String> = self.errors.try_iter().collect();
        self.error(format!("{what}. {}", said.join("\n")).trim())
    }

    /// An error with the program's path in it: another one, of AWS, is called
    /// `copilot` too.
    fn error(&self, what: &str) -> PyErr {
        PyException::new_err(format!("{}: {what}", self.path.display()))
    }
}

impl Drop for Program {
    /// It ends once its input is closed. That is waited for on a thread, so the
    /// model's request goes out meanwhile.
    fn drop(&mut self) {
        drop(self.input.take());
        let (child, folder) = (self.child.take(), std::mem::take(&mut self.folder));
        // Now, since AutoCua may end before the thread does. Windows takes it
        // only once the program has ended.
        let _ = std::fs::remove_dir(&folder);
        std::thread::spawn(move || {
            if let Some(mut child) = child {
                let until = Instant::now() + Duration::from_secs(5);
                while matches!(child.try_wait(), Ok(None)) && Instant::now() < until {
                    std::thread::sleep(Duration::from_millis(50));
                }
                let _ = child.kill();
                let _ = child.wait();
            }
            let _ = std::fs::remove_dir(folder);
        });
    }
}

/// The program's messages, until it ends.
fn read(mut out: impl BufRead, sender: &Sender<Value>) {
    loop {
        let mut size = 0;
        loop {
            let mut line = String::new();
            if out.read_line(&mut line).unwrap_or(0) == 0 {
                return;
            }
            let line = line.trim().to_ascii_lowercase();
            if line.is_empty() {
                break;
            }
            if let Some(length) = line.strip_prefix("content-length:") {
                size = length.trim().parse().unwrap_or(0);
            }
        }
        let mut body = vec![0; size];
        if out.read_exact(&mut body).is_err() {
            return;
        }
        if let Ok(message) = serde_json::from_slice(&body) {
            if sender.send(message).is_err() {
                return;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Where a model's requests go
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Speaks {
    /// Anthropic's Messages: Claude.
    Messages,
    /// OpenAI's Responses: GPT.
    Responses,
    /// OpenAI's chat completions: Gemini, Grok.
    Chat,
}

/// Where one model's requests go and what each has to carry, as the program
/// said it, and what the model takes, as Copilot's own model list says.
struct Endpoint {
    speaks: Speaks,
    url: String,
    headers: Vec<(String, String)>,
    /// The longest answer, in tokens.
    most: Option<i64>,
    /// Its thinking levels. Empty: it has none to choose.
    levels: Vec<String>,
    /// A Claude whose thinking cannot be turned off.
    always_thinks: bool,
}

/// What the program said, by sign-in and model: asked once, then known for as
/// long as this process runs.
static KNOWN: LazyLock<Mutex<HashMap<(String, String), Arc<Endpoint>>>> = LazyLock::new(Mutex::default);

/// Asks the program about `model`. No request to a model is made for it, so it
/// costs nothing.
fn look_up(path: &Path, token: &str, model: &str) -> PyResult<Endpoint> {
    let mut program = Program::start(path, token, WAIT)?;
    let models = available::models(&mut program, token)?;
    let Some(entry) = models.iter().find(|entry| entry["id"] == model) else {
        let names: Vec<&str> = models.iter().filter_map(|entry| entry["id"].as_str()).collect();
        return Err(PyException::new_err(format!(
            "Your GitHub Copilot has no model \"{model}\". It has: {}. In a company, its Copilot admin turns models on.",
            names.join(", ")
        )));
    };
    // A session with everything off that could start something on this computer.
    let session = program.ask(
        "session.create",
        json!({
            "model": model,
            "workingDirectory": program.folder,
            "events": {"streaming": false},
            "tools": {"definitions": [], "availableTools": []},
            "agents": {"localDiscoveryOnly": true},
            "mcp": {"envValueMode": "direct", "enableApps": false, "oauthTokenStorage": "in-memory"},
            "instructions": {"onDemandDiscovery": false},
            "hooks": {"enableRepositoryHooks": false, "hasHandlers": false},
            "git": {"enableHostGitOperations": false},
            "skills": {"enabled": false},
            "permissions": {"request": false},
            "github": {"telemetryEnabled": false},
            "state": {"enableCrossSessionStore": false, "memory": {"enabled": false}},
        }),
    )?;
    let session = &session["sessionId"];
    let answer = program.ask("session.provider.getEndpoint", json!({"sessionId": session, "modelId": model}));
    // The session's files in ~/.copilot go with it.
    let _ = program.ask("session.delete", json!({"sessionId": session}));
    Endpoint::new(model, entry, &answer?)
}

impl Endpoint {
    fn new(model: &str, entry: &Value, answer: &Value) -> PyResult<Self> {
        let (speaks, path) = match (answer["type"].as_str(), answer["wireApi"].as_str()) {
            (Some("anthropic"), _) => (Speaks::Messages, "/v1/messages"),
            (Some("openai"), Some("responses")) => (Speaks::Responses, "/responses"),
            (Some("openai"), _) => (Speaks::Chat, "/chat/completions"),
            (other, _) => {
                let other = other.unwrap_or("nothing");
                return Err(PyException::new_err(format!(
                    "GitHub Copilot speaks \"{other}\" for {model}, which AutoCua does not. Pick another model."
                )));
            }
        };
        let text = |value: &Value| value.as_str().map(String::from);
        let given = answer["headers"].as_object().into_iter().flatten();
        let mut headers: Vec<(String, String)> = given.filter_map(|(k, v)| Some((k.clone(), text(v)?))).collect();
        if !headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("authorization")) {
            headers.extend(text(&answer["apiKey"]).map(|key| ("Authorization".into(), format!("Bearer {key}"))));
        }
        let pass = &answer["sessionToken"];
        headers.extend(text(&pass["header"]).zip(text(&pass["token"])));
        let takes = &entry["capabilities"];
        let levels = entry["supportedReasoningEfforts"].as_array().into_iter().flatten();
        Ok(Endpoint {
            speaks,
            url: answer["baseUrl"].as_str().unwrap_or_default().trim_end_matches('/').to_string() + path,
            headers,
            most: takes["limits"]["max_output_tokens"].as_i64().filter(|most| *most > 0),
            levels: levels.filter_map(text).collect(),
            always_thinks: takes["supports"]["adaptive_thinking"] == "adaptive_only",
        })
    }

    /// The model's own level nearest to `wanted`: the highest one up to it, or
    /// its lowest. A level Copilot does not list for it would be refused.
    fn level(&self, wanted: &str) -> Option<&'static str> {
        let wanted = LEVELS.iter().position(|level| *level == wanted)?;
        let own = |level: &&&str| self.levels.iter().any(|own| own == **level);
        LEVELS[..=wanted].iter().rev().find(own).or_else(|| LEVELS.iter().find(own)).copied()
    }

    /// `body`, a request as AutoCua's own code writes it for the vendor's API,
    /// made one that Copilot takes. Every difference is how GitHub's own two
    /// clients send it, the program and VS Code.
    fn shape(&self, body: &Bound<'_, PyDict>, wanted: Option<&str>, max_tokens: Option<i64>) -> PyResult<()> {
        let py = body.py();
        let set = |key: &str, value: Value| body.set_item(key, pythonize::pythonize(py, &value)?);
        let drop = |from: &Obj<'_>, key: &str| from.call_method1("pop", (key, py.None())).map(|_| ());
        let list = |key: &str| -> PyResult<Vec<Obj<'_>>> {
            body.get_item(key)?.filter(|l| !l.is_none()).map_or(Ok(Vec::new()), |l| l.try_iter()?.collect())
        };
        // Copilot does not know "required", so Claude and Grok are left to choose
        // ("auto"), and the agents ask again after an answer without a call.
        drop(body, "tool_choice")?;
        let tools = list("tools")?;
        let level = wanted.and_then(|wanted| self.level(wanted));
        let mut cap = "max_tokens";
        match self.speaks {
            Speaks::Messages => {
                let own = PyList::empty(py);
                for tool in &tools {
                    let tool = tool.get_item("function")?;
                    let made = PyDict::new(py);
                    made.set_item("name", tool.get_item("name")?)?;
                    made.set_item("description", tool.get_item("description")?)?;
                    made.set_item("input_schema", tool.get_item("parameters")?)?;
                    own.append(made)?;
                }
                if !own.is_empty() {
                    body.set_item("tools", own)?;
                }
                if wanted == Some("none") && !self.always_thinks {
                    set("thinking", json!({"type": "disabled"}))?;
                } else if let Some(level) = level {
                    set("thinking", json!({"type": "adaptive"}))?;
                    set("output_config", json!({"effort": level}))?;
                }
            }
            Speaks::Responses => {
                cap = "max_output_tokens";
                for item in tools.iter().chain(&list("input")?) {
                    drop(item, "async")?;
                }
                if tools.is_empty() {
                    drop(body, "tools")?;
                } else if tools[0].get_item("name")?.eq("step")? {
                    // The one tool that holds the whole turn (../responses.rs).
                    set("tool_choice", json!({"type": "function", "name": "step"}))?;
                }
                if let Some(level) = level {
                    set("reasoning", json!({"effort": level}))?;
                }
            }
            Speaks::Chat => {
                drop(body, "requesty")?;
                drop(body, "temperature")?;
                drop(body, "reasoning_effort")?;
                if let Some(level) = level {
                    body.set_item("reasoning_effort", level)?;
                }
                let model = body.get_item("model")?.map(|model| model.to_string()).unwrap_or_default();
                if !tools.is_empty() && model.starts_with("gemini") {
                    body.set_item("tool_choice", "validated")?;
                }
            }
        }
        let asked = body.get_item(cap)?.and_then(|tokens| tokens.extract::<i64>().ok());
        if let Some(tokens) = max_tokens.or(asked) {
            body.set_item(cap, self.most.map_or(tokens, |most| tokens.min(most)))?;
        }
        Ok(())
    }

    /// Whether `body` has a picture: only its last message ever does.
    fn has_picture(&self, body: &Bound<'_, PyDict>) -> bool {
        let turns = if self.speaks == Speaks::Responses { "input" } else { "messages" };
        let blocks = || body.get_item(turns).ok()??.get_item(-1).ok()?.get_item("content").ok()?.cast_into::<PyList>().ok();
        blocks().is_some_and(|blocks| {
            blocks.iter().filter_map(|block| block.get_item("type").ok()?.extract::<String>().ok()).any(|kind| kind.contains("image"))
        })
    }
}

/// Prompt caching: Claude and GPT-6 keep a history only up to a mark, and
/// Copilot bills by the token. Where the agent's loop set none, the newest turn
/// that stays gets it: a tool's answer or the user's message, never the last
/// message, which is new in every request.
fn mark(messages: &Obj<'_>, name: &str, value: Value) -> PyResult<()> {
    let turns = messages.try_iter()?.collect::<PyResult<Vec<_>>>()?;
    let mut newest = None;
    for turn in turns.iter().rev().skip(1) {
        let content = turn.call_method1("get", ("content",))?;
        if content.is_instance_of::<PyList>() {
            return Ok(());
        }
        let role = turn.get_item("role")?;
        if newest.is_none() && content.is_truthy()? && (role.eq("tool")? || role.eq("user")?) {
            newest = Some((turn, content));
        }
    }
    if let Some((turn, content)) = newest {
        let block = PyDict::new(messages.py());
        block.set_item("type", "text")?;
        block.set_item("text", content)?;
        block.set_item(name, pythonize::pythonize(messages.py(), &value)?)?;
        turn.set_item("content", PyList::new(messages.py(), [block])?)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// CopilotProvider
// ---------------------------------------------------------------------------

/// GitHub Copilot provider for LLM interactions. `api_key` is a GitHub token
/// with Copilot (COPILOT_GITHUB_TOKEN); without one it is the sign-in of
/// GitHub's program.
#[pyclass(frozen, dict, weakref, subclass, name = "CopilotProvider")]
pub struct CopilotProvider;

/// `model`'s endpoint for this provider's sign-in. `refused` is one that Copilot
/// turned down just now, since what it carries runs out: the program is asked
/// again then, unless another thread has done so.
fn endpoint(me: &Obj<'_>, model: &str, refused: Option<&Arc<Endpoint>>) -> PyResult<Arc<Endpoint>> {
    let token = me.getattr("api_key")?.extract::<Option<String>>()?.unwrap_or_default();
    let path: PathBuf = me.getattr("program")?.extract()?;
    let key = (token, model.to_string());
    me.py().detach(|| {
        let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(endpoint) = known.get(&key) {
            if !refused.is_some_and(|refused| Arc::ptr_eq(refused, endpoint)) {
                return Ok(endpoint.clone());
            }
        }
        let endpoint = Arc::new(look_up(&path, &key.0, model)?);
        known.insert(key, endpoint.clone());
        Ok(endpoint)
    })
}

#[pymethods]
impl CopilotProvider {
    #[new]
    #[pyo3(signature = (*_args, **_kwargs))]
    fn new(_args: &Bound<'_, PyTuple>, _kwargs: Option<&Bound<'_, PyDict>>) -> Self {
        CopilotProvider
    }

    #[pyo3(signature = (api_key=None, cli_agent=false, model_info=None, tools=None, max_tokens=None))]
    fn __init__(
        slf: &Bound<'_, Self>,
        api_key: Option<String>,
        cli_agent: bool,
        model_info: Option<Bound<'_, PyDict>>,
        tools: Option<Obj<'_>>,
        max_tokens: Option<i64>,
    ) -> PyResult<()> {
        let py = slf.py();
        slf.setattr("api_key", api_key)?;
        slf.setattr("program", find(py)?.to_string_lossy())?;
        slf.setattr("session", py.import("requests")?.call_method0("Session")?)?;
        slf.setattr("cli_agent", cli_agent)?;
        // The manager changes these two between requests.
        slf.setattr("model_info", model_info.unwrap_or_else(|| PyDict::new(py)))?;
        slf.setattr("tools", tools)?;
        slf.setattr("max_tokens", max_tokens)
    }

    /// Send request to GitHub Copilot
    #[pyo3(signature = (messages, model, annotated_screenshot_base64=None))]
    fn send_request<'py>(
        slf: &Bound<'py, Self>,
        messages: Obj<'py>,
        model: &str,
        annotated_screenshot_base64: Option<Obj<'py>>,
    ) -> PyResult<Obj<'py>> {
        let py = slf.py();
        let me = slf.as_any();
        let speaks = endpoint(me, model, None)?.speaks;
        match speaks {
            Speaks::Messages => mark(&messages, "cache_control", json!({"type": "ephemeral"}))?,
            Speaks::Responses if model.contains("gpt-6") => {
                mark(&messages, "prompt_cache_breakpoint", json!({"mode": "explicit"}))?;
            }
            _ => {}
        }
        let [cli_agent, model_info, tools] = ["cli_agent", "model_info", "tools"].map(|name| me.getattr(name));
        let (cli_agent, model_info, tools) = (cli_agent?, model_info?, tools?);
        let shot = annotated_screenshot_base64;
        if speaks == Speaks::Responses {
            let send = py.import("AutoCua.llm_provider.responses")?.getattr("send")?;
            let kwargs = PyDict::new(py);
            kwargs.set_item("info", model_info)?;
            let extra = PyDict::new(py);
            extra.set_item("store", false)?;
            let none = py.None();
            let args = (me, "", "", FAILED, model, messages, shot, cli_agent, tools, &none, extra, &none);
            return send.call(args, Some(&kwargs));
        }
        let (folder, class) = match speaks {
            Speaks::Messages => ("anthropic", "AnthropicProvider"),
            _ => ("requesty", "RequestyProvider"),
        };
        let kwargs = PyDict::new(py);
        kwargs.set_item("model_info", model_info)?;
        kwargs.set_item("tools", tools)?;
        kwargs.set_item("max_tokens", me.getattr("max_tokens")?)?;
        let class = py.import(format!("AutoCua.llm_provider.{folder}"))?.getattr(class)?;
        let writer = class.call(("", cli_agent), Some(&kwargs))?;
        writer.setattr("session", me)?;
        writer.call_method1("send_request", (messages, model, shot))
    }

    /// Stands in for requests' Session.post in the code that writes the request
    /// (send_request): the address and the key it gives are the vendor's, and
    /// Copilot's own take their place.
    #[pyo3(signature = (_url, json, headers, timeout))]
    fn post<'py>(
        slf: &Bound<'py, Self>,
        _url: Obj<'py>,
        json: Bound<'py, PyDict>,
        headers: Bound<'py, PyDict>,
        timeout: Obj<'py>,
    ) -> PyResult<Obj<'py>> {
        let py = slf.py();
        let me = slf.as_any();
        let model: String = json.as_any().get_item("model")?.extract()?;
        let mut to = endpoint(me, &model, None)?;
        let info = me.getattr("model_info")?;
        let level = py.import("AutoCua.llm_provider")?.getattr("entry_value")?;
        let level: Option<String> = level.call1((info, "effort", me.getattr("cli_agent")?))?.extract()?;
        to.shape(&json, level.as_deref(), me.getattr("max_tokens")?.extract()?)?;
        let mut again = false;
        loop {
            let sent = headers.copy()?;
            for key in ["x-api-key", "Authorization"] {
                sent.call_method1("pop", (key, py.None()))?;
            }
            for (name, value) in &to.headers {
                sent.set_item(name, value)?;
            }
            if to.has_picture(&json) {
                sent.set_item("Copilot-Vision-Request", "true")?;
            }
            let kwargs = PyDict::new(py);
            kwargs.set_item("json", &json)?;
            kwargs.set_item("headers", sent)?;
            kwargs.set_item("timeout", &timeout)?;
            let answer = me.getattr("session")?.call_method("post", (&to.url,), Some(&kwargs)).map_err(|e| {
                let network = py.import("requests").and_then(|requests| requests.getattr("RequestException"));
                match network {
                    Ok(network) if e.is_instance(py, &network) => {
                        PyException::new_err(format!("{FAILED}: {}", e.value(py)))
                    }
                    _ => e,
                }
            })?;
            let status: u16 = answer.getattr("status_code")?.extract()?;
            // A page in place of an answer comes from the network in between.
            if status < 400 && answer.call_method0("json").is_ok() {
                return Ok(answer);
            }
            if again || !matches!(status, 401 | 403) {
                let text: String = answer.getattr("text")?.extract::<String>()?.chars().take(1000).collect();
                return Err(PyException::new_err(format!("{FAILED}: HTTP {status}\nResponse Body: {text}")));
            }
            again = true;
            to = endpoint(me, &model, Some(&to))?;
        }
    }
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let class = m.py().get_type::<CopilotProvider>();
    as_python_class(&class, &m.name()?)?;
    m.add("CopilotProvider", class)
}
