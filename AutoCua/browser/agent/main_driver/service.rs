//! AgentService — Rust port of main_driver/service.py (the agent loop).
//!
//! PyO3 hybrid: this loop is Rust, but it drives the SAME Python modules the
//! original did — tool_registry.service.LLMManager, controller.ControllerView and
//! memory_compression.CompressionController are imported and called over the
//! GIL. The two transcript lists are real Python lists because
//! CompressionController.apply_pending splices them IN PLACE, and they are
//! exposed post-run exactly as before (assistant_messages / tool_responses /
//! last_messages) for the conversation service to persist.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::Duration;

use pyo3::exceptions::{PyException, PyFileNotFoundError, PyIOError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyString};
use regex::Regex;
use serde_json::{json, Map, Value};

use super::view;
use crate::browser::connector::{truthy, BrowserScanner, CHROME_PORT};
use crate::image_to_text::service::{image_line, into_turn, mark, previous_run, ImageToText, Shows};

// Run-boundary request markers: on resume, the bridge entry that ended the
// prior run gets its empty tool slot filled with the NEW run's request, so the
// persisted memory attributes every run's steps to the request that drove
// them. The sentence rides in the bridge's next_goal (prefix match).
const BRIDGE_SIGNATURE: &str = "\"next_goal\": \"Previous run concluded.";

fn request_marker(n: i64, task: &str) -> String {
    format!("<updated_user_request no=\"{n}\">\n{task}\n</updated_user_request no=\"{n}\">")
}

fn re_marker_no() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r#"<updated_user_request no="(\d+)">"#).unwrap())
}

fn re_step_prefix() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?s)^(<Step_no=\d+ />\n)(.*)").unwrap())
}

fn py_err_str(py: Python<'_>, e: &PyErr) -> String {
    e.value(py)
        .str()
        .and_then(|s| s.extract::<String>())
        .unwrap_or_else(|_| e.to_string())
}

fn now_stamp() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// The placeholder in system_prompt.md that is filled with the host OS when
/// the prompt is loaded.
/// Appended to the system prompt for an `async_tools` model (GPT-6 Astra on
/// the Responses endpoint): its calls run after the turn ends and no result
/// reaches it mid-turn, which invites three habits the loop cannot absorb.
/// The shared rules stay as written; the prompt on disk is untouched.
const ASYNC_TOOLS_ADDENDUM: &str = "\n<async_tools>\n\
Your tool calls run after the turn ends, in the order you emit them, and no result reaches you until the next step's input. The rules above are unchanged: one notes call first, then every action whose target is on the current page, stopping where the page must change. Because nothing comes back mid-turn:\n\
- Never write a text message in a turn that contains tool calls, and never state that an action succeeded or failed: that verdict belongs to the next step's Memory, judged on the next input.\n\
- `done` stays the only call of its turn. Never add it after this turn's actions: their results have not arrived, so nothing is verified yet.\n\
- Do not add a `wait` after your actions to let the page load: the scanner waits for the page before the next input.\n\
</async_tools>\n";

const OS_PLACEHOLDER: &str = "{current_os}";

/// Appended to the live user message for a Claude model (quality mode).
/// Claude treats a notes tool as a think step: it calls `agent_memory`, ends
/// its turn to wait for the result, and acts on the NEXT turn - one call per
/// turn and a wasted scan per action. Saying in the live message that the
/// notes never end a turn puts the notes and the actions in one message
/// (measured 2026-10-05 on the desktop driver: 0/5 -> 6/6 together with the
/// matching <blocks> rule in claude_prompt.md and the agent_memory
/// description). Live message only, never persisted.
const CLAUDE_BATCH_REMINDER: &str = "\n\n<critical>This turn must carry the `agent_memory` call AND the action calls that do its \"Doing\" in this one response. `agent_memory` alone is not a step: it has no result, so never end the turn after it.</critical>";

/// The OS this browser runs on, in the prompt's own words: mac, windows or
/// linux.
fn current_os() -> &'static str {
    match std::env::consts::OS {
        "macos" => "mac",
        os => os,
    }
}

/// Clear all contents inside AutoCua/browser/scratchpad/ for a fresh start.
/// With a session_id, only that session's subdirectory is wiped — parallel
/// agents each own scratchpad/{session_id}/ and must not touch each other's.
/// Without one (single-agent run), the whole scratchpad is cleared exactly as
/// before, which also garbage-collects stale session subdirs, except the side
/// panel's task's folder (scratchpad/chat_<id>/) while that task runs: it has a
/// lane of its own beside this run (bridge.rs run_on).
fn cleanup_scratchpad(agent_dir: &PathBuf, session_id: Option<&str>) -> PyResult<()> {
    let mut scratchpad = agent_dir
        .parent()
        .map(|p| p.join("scratchpad"))
        .unwrap_or_else(|| PathBuf::from("scratchpad"));
    if let Some(sid) = session_id {
        scratchpad = scratchpad.join(sid);
    }
    if scratchpad.exists() {
        let entries = std::fs::read_dir(&scratchpad)
            .map_err(|e| PyIOError::new_err(format!("{}: {e}", scratchpad.display())))?;
        let panel_on = session_id.is_none() && crate::browser::bridge::run_on();
        for item in entries.flatten() {
            let path = item.path();
            if panel_on && path.is_dir() && item.file_name().to_string_lossy().starts_with("chat_") {
                continue;
            }
            let res = if path.is_dir() {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_file(&path)
            };
            res.map_err(|e| PyIOError::new_err(format!("{}: {e}", path.display())))?;
        }
    } else {
        std::fs::create_dir_all(&scratchpad)
            .map_err(|e| PyIOError::new_err(format!("{}: {e}", scratchpad.display())))?;
    }
    Ok(())
}

/// Trim an OLDER legacy history step for context: drop 'action' only.
/// LEGACY ONLY: native turns are append-only and never rewritten.
fn trim_history_entry(entry: &str) -> String {
    let (prefix, json_part) = match re_step_prefix().captures(entry) {
        Some(m) => (
            m.get(1).map(|g| g.as_str()).unwrap_or(""),
            m.get(2).map(|g| g.as_str()).unwrap_or(entry),
        ),
        None => ("", entry),
    };
    match serde_json::from_str::<Value>(json_part) {
        Ok(Value::Object(mut data)) => {
            data.shift_remove("action");
            format!("{prefix}{}", view::dumps_pretty(&Value::Object(data)))
        }
        _ => entry.to_string(),
    }
}

/// <persistent_memory>: the agent's OWN live state, rebuilt fresh EVERY step:
/// the todo, the scratchpad, then <skills> (the skills by id and which are
/// loaded; their texts stand in the history, place_skills) and <domain_knowledge> (what is known
/// about the current tab's site, there on its own while the tab is on it),
/// both from controller/skills, then <vault> (the login keys saved for that
/// site, controller/vault), each left out when empty.
fn persistent_memory(todo_list: &str, scratchpad: &str, skills: &str, domain: &str, vault: &str) -> String {
    let todo = todo_list.trim();
    let pad = scratchpad.trim();
    let tail = |block: &str| if block.is_empty() { String::new() } else { format!("\n\n{block}") };
    format!(
        "<persistent_memory>\n<todo_list>\n{}\n</todo_list>\n\n<scratchpad>\n{}\n</scratchpad>{}{}{}\n</persistent_memory>",
        if todo.is_empty() { "none" } else { todo },
        if pad.is_empty() { "none" } else { pad },
        tail(skills),
        tail(domain),
        tail(vault),
    )
}

/// <scraped_index>: the indexes this run's scrapes stored (controller/
/// run_script `index`), one line each, "[n]: title. pending: ...", on every
/// step once there is one. The files are under AutoCua_data/scrapes/<run>/;
/// `index_read` brings one back in full. Empty before the first index.
fn scraped_index_block() -> String {
    let lines = crate::browser::controller::run_script::service::window::index_lines();
    if lines.is_empty() {
        String::new()
    } else {
        format!("<scraped_index>\n{}\n</scraped_index>", lines.join("\n"))
    }
}

/// The <skills> and <domain_knowledge> blocks of <persistent_memory>
/// (controller/skills): the domain knowledge follows the current tab's url
/// first. Each is empty when it has nothing.
fn skills_blocks(py: Python<'_>, scanner: &crate::browser::connector::BrowserScanner) -> (String, String) {
    let url = scanner.current_url(py).unwrap_or_default();
    crate::browser::controller::skills::service::follow_url(&url);
    (crate::browser::controller::skills::service::block(), crate::browser::controller::skills::service::domain_block())
}

/// The loaded skills' texts, each once in the history, where the provider caches
/// it (controller/skills): under the result of the call that loaded it, the newest
/// one. Without such a call in the history (a compression or the exit of scrape
/// mode took it along, or the mode loaded the skill itself) under the request at
/// its top. `messages`: the system prompt and the history, before the live message.
fn place_skills(messages: &Bound<'_, PyList>) -> PyResult<()> {
    let mut open = crate::browser::controller::skills::service::loaded();
    for i in (1..messages.len()).rev() {
        if open.is_empty() {
            return Ok(());
        }
        let turn = messages.get_item(i)?;
        if turn.get_item("role")?.extract::<String>()? != "tool" {
            continue;
        }
        let content: String = turn.get_item("content")?.extract()?;
        let here = crate::browser::controller::skills::service::loaded_by(&content);
        let (texts, rest): (Vec<_>, Vec<_>) = open.into_iter().partition(|(name, _)| here.contains(name));
        open = rest;
        for (_, text) in texts {
            add_text(&turn, &text)?;
        }
    }
    if messages.len() > 1 {
        let top = messages.get_item(1)?;
        for (_, text) in open {
            add_text(&top, &text)?;
        }
    }
    Ok(())
}

/// `text` behind what the turn says.
fn add_text(turn: &Bound<'_, PyAny>, text: &str) -> PyResult<()> {
    let content: String = turn.get_item("content")?.extract()?;
    turn.set_item("content", format!("{content}\n\n{text}"))
}

/// The <vault> block of <persistent_memory> (controller/vault): the key names
/// saved for the current tab's site, empty when there are none.
fn vault_block(py: Python<'_>, scanner: &crate::browser::connector::BrowserScanner) -> String {
    let url = scanner.current_url(py).unwrap_or_default();
    crate::browser::controller::vault::service::block(py, &url)
}

/// <all_tabs>: every open tab with its url — empty string on a digest step.
fn all_tabs_block(all_tabs: &str) -> String {
    let text = all_tabs.trim();
    if text.is_empty() {
        String::new()
    } else {
        format!("<all_tabs>\n{text}\n</all_tabs>")
    }
}

/// Per-step context that survives into the outer error handler so a run dying
/// mid-step can still close the call/result pairing (Python guards the same
/// spot with a NameError check on its closures).
struct StepCtx {
    calls: Vec<Value>,
    /// The `reasoning` call's `ok` results (quality mode), first in every slot.
    note_results: Vec<Value>,
    reject_results: Vec<Value>,
}

enum Flow {
    Continue,
    Break,
}

/// In place of <element_tree> on the steps of scrape mode
/// (RunState::scrape_mode): where the data is and which tools this step has.
/// The scraping skill's text is in the history, loaded as the mode opened at the latest.
fn scrape_mode_block() -> String {
    "<scrape_mode>\nYou are in scrape mode. No page was scanned this step: the records your last read \
     returned, attached to that call above, and a clean screenshot of each screen it covered (with this input, \
     top to bottom, after any screenshot of the page) are the whole input. The only tools this step are `index`, \
     `more`, `scratchpad`, `update_todo`, `skills` and `exit_scrape_mode`; there is no notes call and no page \
     tool. The scraping skill is loaded, its text stands above in your history: follow it. Check the records \
     against the screenshots, then, \
     in the same turn: `index` what the task needs from this chunk (title, pending, value), then `more` for the \
     next 3 screens while what the task needs goes on below, or `exit_scrape_mode` once it is met. A chunk with \
     nothing useful gets no index. The records go to `index`, never to `scratchpad`: the scratchpad takes the \
     milestone and the answer they settle. The screenshots are for this step only. After the exit, the steps of the mode \
     leave your history and your read becomes one line per index it stored; <scraped_index> lists them every \
     step, `index_read` brings one back in full, and the scratchpad keeps what you wrote.\n</scrape_mode>"
        .to_string()
}

/// Whether a step's results, single or batched, include a successful call
/// of one of `tools`.
fn step_called(action_result: &Value, tools: &[&str]) -> bool {
    let is = |r: &Value| {
        r.get("tool").and_then(Value::as_str).is_some_and(|t| tools.contains(&t))
            && r.get("status").and_then(Value::as_str) == Some("success")
    };
    is(action_result)
        || action_result
            .get("results")
            .and_then(Value::as_array)
            .is_some_and(|rs| rs.iter().any(is))
}

/// A run_script of type "scrape", or a `more`, brought records back (its
/// result carries `scrape_mode`, controller/run_script): scrape mode from the
/// next step. A read that brought nothing opens no mode.
fn called_scrape(action_result: &Value) -> bool {
    let opened = |r: &Value| {
        matches!(r.get("tool").and_then(Value::as_str), Some("run_script" | "more"))
            && r.get("status").and_then(Value::as_str) == Some("success")
            && r.get("scrape_mode").and_then(Value::as_bool) == Some(true)
    };
    opened(action_result)
        || action_result
            .get("results")
            .and_then(Value::as_array)
            .is_some_and(|rs| rs.iter().any(opened))
}

/// `exit_scrape_mode` ran: back to the page from the next step.
fn called_exit(action_result: &Value) -> bool {
    step_called(action_result, &["exit_scrape_mode"])
}

/// `exit_scrape_mode` ran: the steps of scrape mode leave the history,
/// assistant turns and results alike. The step whose run_script read opened
/// the mode stays, with its data; what the mode's steps did is on disk
/// already (the scratchpad, the todo).
fn retire_scrape_mode(am: &Bound<'_, PyList>, tr: &Bound<'_, PyList>, start: usize) -> PyResult<()> {
    let n = am.len();
    if start + 1 < n {
        am.del_slice(start + 1, n)?;
    }
    let n = tr.len();
    if start + 1 < n {
        tr.del_slice(start + 1, n)?;
    }
    Ok(())
}

/// The mode stored indexes (window.rs mode_indexes): the read that opened it
/// no longer needs its records in the history. In the slot of the step that
/// read, its result becomes one line per index, "stored at index [n]:
/// title. pending: ..."; a batched step keeps its other results. A mode that
/// stored nothing leaves the read as it was.
fn point_scrape_at_indexes(
    tr: &Bound<'_, PyList>,
    start: usize,
    stored: &[(usize, String, String)],
) -> PyResult<()> {
    if stored.is_empty() || start >= tr.len() {
        return Ok(());
    }
    let raw: String = match tr.get_item(start)?.extract() {
        Ok(s) => s,
        Err(_) => return Ok(()),
    };
    let Ok(Value::Array(mut items)) = serde_json::from_str::<Value>(&raw) else {
        return Ok(());
    };
    let lines: Vec<String> = stored
        .iter()
        .map(|(n, title, pending)| format!("stored at index [{n}]: {}. pending: {pending}", title.trim()))
        .collect();
    let mut pointer = json!({"status": "success", "tool": "run_script", "message": lines.join("\n")});
    if let Some(dir) = crate::browser::controller::run_script::service::window::run_dir() {
        // Where the files are: a run continued from this history adopts the
        // folder again (seeded_scrapes_dir), so the lines stay true.
        pointer["scrapes_dir"] = json!(dir.to_string_lossy());
    }
    let is_read = |r: &Value| {
        matches!(r.get("tool").and_then(Value::as_str), Some("run_script" | "more"))
            && r.get("scrape_mode").and_then(Value::as_bool) == Some(true)
    };
    let mut changed = false;
    for item in items.iter_mut() {
        let Some(content) = item.get("content").and_then(Value::as_str) else { continue };
        let Ok(mut result) = serde_json::from_str::<Value>(content) else { continue };
        if is_read(&result) {
            result = pointer.clone();
        } else if let Some(batch) = result.get_mut("results").and_then(Value::as_array_mut) {
            let mut hit = false;
            for r in batch.iter_mut() {
                if is_read(r) {
                    *r = pointer.clone();
                    hit = true;
                }
            }
            if !hit {
                continue;
            }
        } else {
            continue;
        }
        item["content"] = Value::String(view::dumps_pretty(&result));
        changed = true;
    }
    if changed {
        tr.set_item(start, view::encode_results(&items))?;
    }
    Ok(())
}

/// The scrapes folder the seeded history points at: the last tool result
/// carrying one (a scrape mode's exit pointer, point_scrape_at_indexes), if
/// any. A batched step's envelope is searched too.
fn seeded_scrapes_dir(tr: &Bound<'_, PyList>) -> Option<std::path::PathBuf> {
    let dir_of = |v: &Value| v.get("scrapes_dir").and_then(Value::as_str).map(str::to_string);
    let mut found: Option<String> = None;
    for item in tr.iter() {
        let Ok(raw) = item.extract::<String>() else { continue };
        for result in view::decode_results(&raw) {
            let Some(content) = result.get("content").and_then(Value::as_str) else { continue };
            let dir = match serde_json::from_str::<Value>(content) {
                Ok(value) => dir_of(&value).or_else(|| {
                    value
                        .get("results")
                        .and_then(Value::as_array)
                        .and_then(|rs| rs.iter().rev().find_map(dir_of))
                }),
                // The slot of a compressed stretch (view::compression_slot):
                // the folder on its last line.
                Err(_) => content
                    .lines()
                    .rev()
                    .find_map(|l| l.strip_prefix(view::SCRAPES_FOLDER_LINE))
                    .map(|d| d.trim().to_string()),
            };
            if dir.is_some() {
                found = dir;
            }
        }
    }
    found.map(std::path::PathBuf::from)
}

struct RunState {
    assistant_messages: Py<PyAny>,
    tool_responses: Py<PyAny>,
    last_messages: Py<PyAny>,
    /// Scrape mode: set when a step's run_script scrape (or `more`) brought
    /// records, cleared when `exit_scrape_mode` runs. While set, a step
    /// carries the read alone - no scan, no tree, no element ids - and the
    /// schema holds only the tools of the job (LLMManager::set_scrape_step).
    scrape_mode: bool,
    /// The history slot of the step that opened the mode: at
    /// `exit_scrape_mode` everything after it leaves the history
    /// (retire_scrape_mode).
    scrape_start: Option<usize>,
    /// The pictures of the screens the last scrape read covered
    /// (run_script window.rs): sent with the next input, once.
    scrape_shots: Vec<String>,
}

#[pyclass(frozen)]
pub struct AgentService {
    speed: String,
    headless: bool,
    save_conversation: bool,
    browser_port: u16,
    system_prompt: String,
    llm_manager: Py<crate::browser::tool_registry::service::LLMManager>,
    stop_event: Option<Py<PyAny>>,
    scanner: Py<BrowserScanner>,
    controller: crate::browser::controller::view::ControllerView,
    compression: Py<PyAny>,
    text_callback: Option<Py<PyAny>>,
    tool_callback: Option<Py<PyAny>>,
    token_callback: Option<Py<PyAny>>,
    prior_history: Option<Py<PyAny>>,
    /// Turns each step's screenshot into text, beside the run. None when it
    /// could not be built: the run then goes on as one without it.
    images: Option<Py<ImageToText>>,
    /// A chat of the app or the extension: its history is saved and goes on.
    chat: bool,
    /// One agent of several, or a sub-agent: nobody reads its history after.
    single_tab: bool,
    state: Mutex<RunState>,
}

impl AgentService {
    /// Tells the image-to-text agent the step just added to the history: its
    /// screenshot's text goes there, and its calls go with the next one.
    fn tie_image_text(&self, am: &Bound<'_, PyList>, calls: &[Value]) -> PyResult<()> {
        if let Some(images) = &self.images {
            images.get().added(am.get_item(am.len() - 1)?.cast_into::<PyString>()?, calls);
        }
        Ok(())
    }

    /// The context size that starts a compression: the one every agent has, and
    /// on top of it the loaded skills, which no compression makes smaller. At most
    /// 200,000, so a context of 262,000 still holds the next step. Not for a model
    /// whose answers are capped at 10,000 tokens: its table entry (llm_provider)
    /// keeps them that short because its context holds little more than that
    /// size, so there the skills count like everything else.
    fn skills_do_not_count(&self, py: Python<'_>) -> PyResult<()> {
        let agents: i64 = py
            .import("AutoCua.agent_native.memory_compression.controller")?
            .getattr("COMPRESS_THRESHOLD")?
            .extract()?;
        let answer = self.llm_manager.get().primary_model_info.get("max_tokens").and_then(Value::as_i64);
        let skills = match answer {
            Some(cap) if cap <= 10_000 => 0,
            _ => crate::browser::controller::skills::service::loaded_tokens() as i64,
        };
        self.compression.bind(py).setattr("_threshold", (agents + skills).min(agents.max(200_000)))
    }

    fn stop_set(&self, py: Python<'_>) -> PyResult<bool> {
        match &self.stop_event {
            Some(ev) => ev.bind(py).call_method0("is_set")?.is_truthy(),
            None => Ok(false),
        }
    }

    /// The model's reply to this step, or None once Stop is pressed while it is
    /// awaited. The call runs on a thread of its own, looked at every tenth of a
    /// second, so a Stop ends the run at once: waited on whole, a call and its two
    /// retries kept a stopped run going for 47 s on a stalled upload, and then ended
    /// it with that error (owner, 2026-12-10). A call let go of tries no more
    /// (send_until) and its reply is thrown away; one that failed after the Stop is
    /// a stop too. Ctrl+C is heard the same way.
    fn send_or_stop(
        &self,
        py: Python<'_>,
        msgs: Vec<Value>,
        shots: Vec<String>,
    ) -> PyResult<Option<crate::browser::tool_registry::service::SendOutcome>> {
        let manager = self.llm_manager.clone_ref(py);
        let stopped = Arc::new(AtomicBool::new(false));
        let flag = stopped.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("browser-model-call".into())
            .spawn(move || {
                let _ = tx.send(manager.get().send_until(&msgs, &shots, &flag));
            })
            .map_err(|e| PyException::new_err(format!("could not start the model call: {e}")))?;
        // Behind a Mutex, the receiver (not Sync) can be waited on without the GIL.
        let rx = Mutex::new(rx);
        loop {
            let got = py.detach(|| rx.lock().ok().map(|r| r.recv_timeout(Duration::from_millis(100))));
            match got {
                Some(Ok(reply)) => {
                    if reply.is_err() && self.stop_set(py)? {
                        return Ok(None);
                    }
                    return reply.map(Some).map_err(PyErr::from);
                }
                Some(Err(mpsc::RecvTimeoutError::Timeout)) => {}
                _ => return Err(PyException::new_err("the model call ended without a reply")),
            }
            let heard = py.check_signals().and_then(|_| self.stop_set(py));
            if !matches!(heard, Ok(false)) {
                stopped.store(true, Ordering::Relaxed);
                return heard.map(|_| None);
            }
        }
    }

    /// Push a tool-flow event to the frontend bottom chain (best-effort).
    fn emit_flow(&self, py: Python<'_>, event: &str, payload: Option<&Value>) {
        let Some(cb) = &self.tool_callback else { return };
        let payload_obj: Py<PyAny> = match payload {
            Some(v) => match pythonize::pythonize(py, v) {
                Ok(o) => o.unbind(),
                Err(_) => return,
            },
            None => py.None(),
        };
        let _ = cb.call1(py, (event, payload_obj));
    }

    fn release_all_inputs(&self) -> PyResult<()> {
        self.controller.controller_service.release_all_inputs();
        Ok(())
    }

    fn provider_name(&self) -> String {
        self.llm_manager.get().provider.clone()
    }

    fn model_name(&self) -> String {
        self.llm_manager.get().model_short_name.clone()
    }

    /// Read the current todo list from the task tracker's todo.md file.
    fn read_todo_from_file(&self) -> String {
        let p = &self.controller.todo_tracker.todo_file;
        if !p.exists() {
            return String::new();
        }
        match std::fs::read_to_string(p) {
            Ok(s) => s.trim().to_string(),
            Err(e) => {
                println!("Error reading todo file: {e}");
                String::new()
            }
        }
    }

    /// Read the current scratchpad entries from the scratchpad service's file.
    fn read_scratchpad_from_file(&self) -> String {
        let p = &self.controller.scratchpad_service.scratchpad_file;
        if !p.exists() {
            return String::new();
        }
        match std::fs::read_to_string(p) {
            Ok(s) => s.trim().to_string(),
            Err(e) => {
                println!("Error reading scratchpad file: {e}");
                String::new()
            }
        }
    }

    /// Save raw LLM response before any parsing/normalization.
    fn save_raw_response(&self, raw_response: &str, step_number: i64) {
        if !self.save_conversation {
            return;
        }
        let path = PathBuf::from("raw_reasoning").join(format!("raw_response_{step_number}.txt"));
        if let Err(e) = std::fs::write(&path, raw_response) {
            println!("Error saving raw response: {e}");
        }
    }

    /// Cached messages carry content as a list of {type,text,...} blocks.
    fn message_text(content: &Bound<'_, PyAny>) -> PyResult<String> {
        if let Ok(list) = content.cast::<PyList>() {
            let mut parts: Vec<String> = Vec::new();
            for item in list.iter() {
                if let Ok(d) = item.cast::<PyDict>() {
                    let text = match d.get_item("text")? {
                        Some(t) => t.str()?.extract()?,
                        None => String::new(),
                    };
                    parts.push(text);
                }
            }
            return Ok(parts.join("\n"));
        }
        if let Ok(s) = content.cast::<PyString>() {
            return s.extract();
        }
        content.str()?.extract()
    }

    /// Save a numbered conversation file rendering the EXACT payload sent
    /// this step plus this step's freshly generated response.
    fn save_conversation_snapshot(
        &self,
        py: Python<'_>,
        messages: &Bound<'_, PyList>,
        current_assistant_response: &str,
        image_sent: bool,
        interaction_count: i64,
    ) {
        let attempt = (|| -> PyResult<()> {
            let file = PathBuf::from("conversation")
                .join(format!("conversation_{interaction_count}.txt"));
            let mut out = String::new();
            out.push_str("=== CONVERSATION LOG ===\n");
            out.push_str(&format!("Session Started: {}\n", now_stamp()));
            out.push_str(&format!("Provider: {}\n", self.provider_name()));
            out.push_str(&format!("Model: {}\n", self.model_name()));
            out.push_str(&format!("Current Interaction: #{interaction_count}\n"));
            out.push_str(&"=".repeat(60));
            out.push_str("\n\n");

            for m in messages.iter() {
                let role: String = match m.call_method1("get", ("role", "?")) {
                    Ok(r) => r.str()?.extract::<String>()?.to_uppercase(),
                    Err(_) => "?".to_string(),
                };
                let content = m.call_method1("get", ("content", ""))?;
                if role == "SYSTEM" {
                    out.push_str("=== SYSTEM PROMPT ===\n");
                    out.push_str(&Self::message_text(&content)?);
                    out.push_str("\n\n");
                    out.push_str(&"=".repeat(60));
                    out.push_str("\n\n");
                } else {
                    if role == "TOOL" && Self::message_text(&content)? == view::REASONING_RESULT {
                        continue; // the `reasoning` call's `ok`: wire plumbing, not memory
                    }
                    out.push_str(&format!("--- {role} ---\n"));
                    let tool_calls = m.call_method1("get", ("tool_calls",))?;
                    if tool_calls.is_truthy()? {
                        // A native assistant turn carries its substance in the
                        // tool_calls (the `reasoning` call, or the notes on the
                        // action calls in older saves) — render
                        // it the readable four-block way.
                        let calls: Value = pythonize::depythonize(&tool_calls)?;
                        out.push_str(&view::snapshot_turn(&Self::message_text(&content)?, &calls));
                    } else {
                        out.push_str(&Self::message_text(&content)?);
                    }
                    out.push_str("\n\n");
                }
            }

            if image_sent {
                out.push_str("[Screenshot sent with the latest user message]\n\n");
            }
            out.push_str(&format!(
                "--- ASSISTANT (response - step {interaction_count}) ---\n"
            ));
            out.push_str(current_assistant_response);
            out.push('\n');

            std::fs::write(&file, out).map_err(|e| PyIOError::new_err(e.to_string()))?;
            println!("Memory snapshot saved: conversation_{interaction_count}.txt");
            Ok(())
        })();
        if let Err(e) = attempt {
            println!("Error saving conversation snapshot: {}", py_err_str(py, &e));
        }
    }

    fn save_conversation_files(
        &self,
        py: Python<'_>,
        messages: &Bound<'_, PyList>,
        current_assistant_response: &str,
        image_sent: bool,
        interaction_count: i64,
    ) {
        if self.save_conversation {
            self.save_conversation_snapshot(
                py,
                messages,
                current_assistant_response,
                image_sent,
                interaction_count,
            );
        }
    }
}

/// The call/result pairing closers — a saved tool call with no matching
/// result is a malformed transcript every provider rejects on resume.
fn pair_results(
    tr: &Bound<'_, PyList>,
    calls: &[Value],
    note_results: &[Value],
    reject_results: &[Value],
    action_result: &Value,
) -> PyResult<()> {
    let batch = action_result.get("results").and_then(Value::as_array);
    let paired: Vec<Value> = if let (false, Some(batch)) = (calls.is_empty(), batch) {
        if batch.len() == calls.len() {
            calls
                .iter()
                .enumerate()
                .map(|(idx, c)| {
                    json!({
                        "tool_call_id": c["id"].clone(),
                        "content": view::dumps_pretty(&batch[idx]),
                    })
                })
                .collect()
        } else {
            whole_envelope(calls, action_result)
        }
    } else if !calls.is_empty() {
        whole_envelope(calls, action_result)
    } else {
        Vec::new()
    };
    if !tr.is_empty() {
        let mut all: Vec<Value> = note_results.to_vec();
        all.extend(reject_results.iter().cloned());
        all.extend(paired);
        tr.set_item(tr.len() - 1, view::encode_results(&all))?;
    }
    Ok(())
}

fn whole_envelope(calls: &[Value], compacted: &Value) -> Vec<Value> {
    let envelope = view::dumps_pretty(compacted);
    let mut paired = vec![json!({
        "tool_call_id": calls[0]["id"].clone(),
        "content": envelope,
    })];
    for c in &calls[1..] {
        paired.push(json!({
            "tool_call_id": c["id"].clone(),
            "content": "(result included in the first tool result of this batch)",
        }));
    }
    paired
}

/// Drop this step's turn and its empty slot — nothing ran, so there is
/// nothing to remember. Returns true when it dropped something.
fn discard_step(
    am: &Bound<'_, PyList>,
    tr: &Bound<'_, PyList>,
    normalized: &str,
) -> PyResult<bool> {
    if am.is_empty() || tr.is_empty() {
        return Ok(false);
    }
    let last_slot_none = tr.get_item(tr.len() - 1)?.is_none();
    let last_entry: Option<String> = am.get_item(am.len() - 1)?.extract().ok();
    if last_slot_none && last_entry.as_deref() == Some(normalized) {
        am.call_method0("pop")?;
        tr.call_method0("pop")?;
        return Ok(true);
    }
    Ok(false)
}

/// Last resort for a run dying mid-step: record the note against every call
/// so nothing dangles.
fn close_pairing(
    tr: &Bound<'_, PyList>,
    calls: &[Value],
    note_results: &[Value],
    reject_results: &[Value],
    note: &str,
) -> PyResult<()> {
    if tr.is_empty() {
        return Ok(());
    }
    let last_is_none = tr.get_item(tr.len() - 1)?.is_none();
    if last_is_none && (!calls.is_empty() || !reject_results.is_empty() || !note_results.is_empty()) {
        let mut all: Vec<Value> = note_results.to_vec();
        all.extend(reject_results.iter().cloned());
        for c in calls {
            all.push(json!({"tool_call_id": c["id"].clone(), "content": note}));
        }
        tr.set_item(tr.len() - 1, view::encode_results(&all))?;
    }
    Ok(())
}

#[pymethods]
impl AgentService {
    /// cli_callback is accepted for GUI parity with the desktop agents; the
    /// browser driver has no CLI agent, so it is ignored. **_extra absorbs
    /// kwargs meant for other agents (external_terminal) — agent_launcher's
    /// signature filter forwards everything to an extension type.
    /// ask_callback: the app's Browser mode alone passes it, so only that run
    /// has user_choice and ask_user (ControllerView::ask_user).
    #[new]
    #[pyo3(signature = (provider, model, save_conversation=false, frontend_callback=None,
        text_callback=None, web_callback=None, shell_callback=None, cli_callback=None,
        tool_callback=None, token_callback=None, api_key=None, stop_event=None,
        prior_history=None, speed=None, headless=false, browser_port=None,
        session_id=None, single_tab=false, browser_profile=None, fullscreen=false,
        ask_callback=None, **_extra))]
    #[allow(clippy::too_many_arguments)]
    fn new(
        py: Python<'_>,
        provider: String,
        model: String,
        save_conversation: bool,
        frontend_callback: Option<Py<PyAny>>,
        text_callback: Option<Py<PyAny>>,
        web_callback: Option<Py<PyAny>>,
        shell_callback: Option<Py<PyAny>>,
        cli_callback: Option<Py<PyAny>>,
        tool_callback: Option<Py<PyAny>>,
        token_callback: Option<Py<PyAny>>,
        api_key: Option<Py<PyAny>>,
        stop_event: Option<Py<PyAny>>,
        prior_history: Option<Bound<'_, PyAny>>,
        speed: Option<Bound<'_, PyAny>>,
        headless: bool,
        browser_port: Option<Bound<'_, PyAny>>,
        session_id: Option<String>,
        single_tab: bool,
        browser_profile: Option<String>,
        fullscreen: bool,
        ask_callback: Option<Py<PyAny>>,
        _extra: Option<Bound<'_, PyDict>>,
    ) -> PyResult<Self> {
        let _ = cli_callback;
        let agent_dir = crate::browser::agent_dir(py)?;

        // Parallel runs hand each agent a session id (scopes the shared
        // scratchpad) and single_tab=true (one dedicated tab, no tab tools).
        let session_id = session_id.filter(|s| !s.trim().is_empty());

        // Clean up scratchpad for a fresh start
        cleanup_scratchpad(&agent_dir, session_id.as_deref())?;

        // Speed mode: "fast" swaps in fast_system_prompt.md AND the `memory`
        // notes tool for the `reasoning` one. The two halves move together or not
        // at all: without the fast prompt the WHOLE mode falls back to quality
        // rather than run that contradiction.
        let speed_str = match &speed {
            Some(v) if !v.is_none() => v.str()?.extract::<String>()?.to_lowercase(),
            _ => "quality".to_string(),
        };
        let requested = if speed_str == "fast" { "fast" } else { "quality" };
        let mut speed_final = requested.to_string();
        if requested == "fast"
            && !agent_dir.join("main_driver").join("fast_system_prompt.md").exists()
        {
            println!(
                "speed=\"fast\" needs fast_system_prompt.md, which the browser agent \
                 does not have yet - running in quality mode \
                 (thinking + memory + next_goal)."
            );
            speed_final = "quality".to_string();
        }

        // LLM manager — Rust, same crate. It stays a pyclass because the
        // compression controller receives the INSTANCE and the CLASS and
        // builds its own second text-mode manager from them.
        let api_key_str: Option<String> = match &api_key {
            Some(k) => {
                let b = k.bind(py);
                if b.is_none() { None } else { Some(b.str()?.extract::<String>()?) }
            }
            None => None,
        };
        let llm_manager = Py::new(
            py,
            crate::browser::tool_registry::service::LLMManager::build(
                py, &provider, &model, api_key_str, false, "main", &speed_final, single_tab,
                ask_callback.is_some(),
            )?,
        )?;

        // The browser. Extension mode (the owner, 2026-10-03: "debug only for the
        // headless, everything else extension based"): a headful run, a parallel run's
        // agents included, drives the person's own Chrome through the AutoCua
        // extension, with no debugging port (bridge.rs take_chrome: a Chrome already
        // running with the extension is used as it is, one running without it is quit
        // and started again with its session, none is started; several agents are each
        // on a line of their own, bridge.rs config.json). The debugging port is for a
        // headless run alone: nothing of the person's to share, a browser of the
        // agent's own on its own profile folder.
        let port_named = match &browser_port {
            Some(v) => !v.is_none() && v.is_truthy()?,
            None => false,
        };
        let browser_port_num: u16 = match &browser_port {
            Some(v) if port_named => v.extract::<i64>()? as u16,
            _ => CHROME_PORT,
        };
        let headless_flag = headless;
        let connector_dir = crate::browser::connector_dir(py)?;
        // Chrome itself, installed now if it is missing (utils/chrome.py).
        crate::browser::ensure_chrome(py);
        let scanner = if !headless_flag {
            // A named profile (tests) is a user data folder of the agent's own; none
            // names the person's Chrome. Resolved on the PYTHON side: AutoCua/__init__.py
            // alone knows where AutoCua_data lives.
            let user_data = match browser_profile.as_deref() {
                Some(name) => Some(crate::browser::browser_profile_dir(py, Some(name))?),
                None => None,
            };
            let src = connector_dir.join("AutoCuaBridge");
            let bridge = py
                .detach(move || crate::browser::bridge::open_on_chrome(&src, user_data))
                .map_err(PyErr::from)?;
            let scanner = BrowserScanner::create(&connector_dir, 0, frontend_callback, None, single_tab);
            if let Ok(mut inner) = scanner.inner.lock() {
                inner.set_bridge(bridge);
                // run_agent(fullscreen=True): the window in the system's full screen.
                // Headless (below) has no screen, so the flag does nothing there.
                inner.set_fullscreen(fullscreen);
            }
            Py::new(py, scanner)?
        } else {
            // `browser_profile` names a separate user-data-dir (the `web` tool's
            // browser-agent fallback passes "web_fallback") so a headless run never
            // collides with a visible Chrome already holding the default profile: on
            // Windows that collision is silent, Chrome hands the launch to the running
            // instance and the debug port never opens.
            crate::browser::ensure_browser(py, browser_port_num, headless_flag);
            let profile = crate::browser::browser_profile_dir(py, browser_profile.as_deref()).ok();
            let launch_profile = profile.clone();
            py.detach(move || {
                crate::browser::connector::launch_chrome_impl(browser_port_num, headless_flag, launch_profile)
            })
            .map_err(PyErr::from)?;
            let scanner = Py::new(
                py,
                BrowserScanner::create(&connector_dir, browser_port_num, frontend_callback, None, single_tab),
            )?;
            // If the browser goes away mid-run, the scanner starts it again the
            // same way and reopens the agent's tabs (ScannerInner::revive).
            if let Ok(mut inner) = scanner.get().inner.lock() {
                inner.set_relaunch(headless_flag, profile);
            }
            scanner
        };

        // Fast mode's cursor is never waited for: the point of the mode is
        // that every tool fires the moment the previous one has landed, so the
        // page plays a quick glide and press on its own while the real action
        // goes out at once, and there is no bubble (owner, 2026-12-21).
        if speed_final == "fast" {
            if let Ok(mut inner) = scanner.get().inner.lock() {
                inner.set_cursor_quick(true);
                // A short wait for the page (owner, 2026-12-21).
                inner.set_fast_scan(true);
            }
        }

        // The second agent, which turns each step's screenshot into text
        // (image_to_text): in fast mode, and in quality mode on a Claude model
        // (owner, 2026-12-26). On any other model quality mode's own `memory`
        // keeps what a page showed (owner, 2026-12-24). A run goes on without
        // it when it cannot be built.
        let main = llm_manager.get();
        let key = main.runtime_api_key.clone();
        let images = if speed_final == "fast" || main.claude {
            ImageToText::beside(py, Shows::Page, &main.provider, &main.model_short_name, key)
        } else {
            None
        };
        let chat = ask_callback.is_some();

        // Controller — pure Rust in the same crate, driving the same scanner.
        // web_callback/shell_callback are accepted for GUI parity only; no
        // current tool uses them.
        let _ = (&web_callback, &shell_callback, &api_key);
        let browser_dir = agent_dir
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_default();
        let controller = crate::browser::controller::view::ControllerView::new(
            &browser_dir,
            session_id.as_deref(),
            single_tab,
            scanner.get().inner.clone(),
            stop_event.as_ref().map(|e| e.clone_ref(py)),
            ask_callback,
            tool_callback.as_ref().map(|cb| cb.clone_ref(py)),
        )
        .map_err(|e| PyIOError::new_err(e.to_string()))?;

        // Load system prompt — __init__ already downgraded the speed, so the
        // prompt and the tool schema are guaranteed to agree here.
        // A Claude model in quality mode runs on its own prompt, with the
        // `agent_memory` notes tool the manager picked for it, as on desktop.
        let prompt_name = if speed_final == "fast" {
            "fast_system_prompt.md"
        } else if llm_manager.get().claude {
            "claude_prompt.md"
        } else {
            "system_prompt.md"
        };
        let prompt_path = agent_dir.join("main_driver").join(prompt_name);
        let mut system_prompt = match std::fs::read_to_string(&prompt_path) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(PyFileNotFoundError::new_err(format!(
                    "{prompt_name} file not found in the agent directory"
                )));
            }
            Err(e) => {
                return Err(PyException::new_err(format!(
                    "Error loading system prompt: {e}"
                )));
            }
        };
        // One prompt serves every platform, so the OS is filled in here:
        // shortcuts differ (cmd on mac, ctrl elsewhere) and the model has to
        // know which keyboard it is driving. A prompt without the placeholder
        // is left exactly as written.
        if system_prompt.contains(OS_PLACEHOLDER) {
            system_prompt = system_prompt.replace(OS_PLACEHOLDER, current_os());
        }
        if single_tab {
            // Overrides the base prompt's tab guidance without editing the
            // file: this agent has no tab tools and must never plan around
            // them. It never learns that parallel agents exist.
            system_prompt.push_str(
                "\n<single_tab_mode>\n\
                 This session drives ONE dedicated tab for the entire run. \
                 `new_tab`, `switch_tab` and `close_tab` DO NOT EXIST here - \
                 ignore any guidance mentioning them. To reach a different \
                 page, navigate the current tab: `update_tab` (open a url) or \
                 `navigate_tab` (back/forward/reload). <all_tabs> always \
                 shows exactly your one tab.\n\
                 </single_tab_mode>\n",
            );
        }
        if llm_manager.get().async_tools() {
            system_prompt.push_str(ASYNC_TOOLS_ADDENDUM);
        }

        // Clear the previous debug folder (CWD-relative), and the conversation
        // and raw_reasoning ones only when this run saves its conversation:
        // one that does not leaves the last saved run where it is.
        let folders: &[&str] = if save_conversation {
            &["conversation", "debug", "raw_reasoning"]
        } else {
            &["debug"]
        };
        for &folder in folders {
            let p = PathBuf::from(folder);
            if p.exists() {
                std::fs::remove_dir_all(&p)
                    .map_err(|e| PyIOError::new_err(format!("{folder}: {e}")))?;
            }
        }

        if save_conversation {
            std::fs::create_dir_all("conversation")
                .map_err(|e| PyIOError::new_err(format!("conversation: {e}")))?;
            // Initialize the conversation file with header information.
            let init = (|| -> PyResult<()> {
                let mut head = String::new();
                head.push_str("=== CONVERSATION LOG ===\n");
                head.push_str(&format!("Session Started: {}\n", now_stamp()));
                head.push_str(&format!("Provider: {}\n", llm_manager.get().provider));
                head.push_str(&format!("Model: {}\n", llm_manager.get().model_short_name));
                head.push_str(&"=".repeat(60));
                head.push_str("\n\n=== SYSTEM PROMPT ===\n");
                head.push_str(&system_prompt);
                head.push_str("\n\n");
                head.push_str(&"=".repeat(60));
                head.push_str("\n\n");
                std::fs::write(PathBuf::from("conversation").join("conversation.txt"), head)
                    .map_err(|e| PyIOError::new_err(e.to_string()))
            })();
            if let Err(e) = init {
                println!("Error initializing conversation file: {}", py_err_str(py, &e));
            }
            std::fs::create_dir_all("raw_reasoning")
                .map_err(|e| PyIOError::new_err(format!("raw_reasoning: {e}")))?;
        }

        // Resumable chat memory (UI path only) — only a dict counts.
        let prior = match &prior_history {
            Some(v) if v.cast::<PyDict>().is_ok() => Some(v.clone().unbind()),
            _ => None,
        };

        // Runtime memory compression (rolling handoff): the dump/entry hooks
        // are this driver's OWN — the pyfunctions exported by this module's
        // browser part.
        let own_mod = py
            .import("AutoCua.agent_native")
            .or_else(|_| py.import("agent_native"))?
            .getattr("browser")?;
        let compression_cls =
            py.import("AutoCua.memory_compression.controller")?
                .getattr("CompressionController")?;
        let comp_kwargs = PyDict::new(py);
        comp_kwargs.set_item("dump_builder", own_mod.getattr("compression_dump")?)?;
        comp_kwargs.set_item("synthetic_entry", own_mod.getattr("compression_entry")?)?;
        let compression = compression_cls.call(
            (
                llm_manager.clone_ref(py),
                py.get_type::<crate::browser::tool_registry::service::LLMManager>(),
                match &token_callback {
                    Some(c) => c.clone_ref(py).into_any(),
                    None => py.None(),
                },
                match &stop_event {
                    Some(e) => e.clone_ref(py).into_any(),
                    None => py.None(),
                },
            ),
            Some(&comp_kwargs),
        )?;

        Ok(AgentService {
            speed: speed_final,
            headless,
            save_conversation,
            browser_port: browser_port_num,
            system_prompt,
            llm_manager,
            stop_event,
            scanner,
            controller,
            compression: compression.unbind(),
            text_callback,
            tool_callback,
            token_callback,
            prior_history: prior,
            images,
            chat,
            single_tab,
            state: Mutex::new(RunState {
                scrape_mode: false,
                scrape_start: None,
                scrape_shots: Vec::new(),
                assistant_messages: PyList::empty(py).into_any().unbind(),
                tool_responses: PyList::empty(py).into_any().unbind(),
                last_messages: py.None(),
            }),
        })
    }

    #[getter]
    fn assistant_messages(&self, py: Python<'_>) -> Py<PyAny> {
        self.state.lock().unwrap().assistant_messages.clone_ref(py)
    }

    /// The image-to-text agent of this run, for a chat's `finish`
    /// (ui/service.py). None when there is none.
    #[getter]
    fn images(&self, py: Python<'_>) -> Option<Py<ImageToText>> {
        self.images.as_ref().map(|images| images.clone_ref(py))
    }

    #[getter]
    fn tool_responses(&self, py: Python<'_>) -> Py<PyAny> {
        self.state.lock().unwrap().tool_responses.clone_ref(py)
    }

    #[getter]
    fn last_messages(&self, py: Python<'_>) -> Py<PyAny> {
        self.state.lock().unwrap().last_messages.clone_ref(py)
    }

    /// The chat's tabs as this request left them, for agent_conversation
    /// save_run `tabs` (browser.rs session_tabs). None when there are none.
    #[getter]
    fn tabs(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let inner = self.scanner.get().inner.clone();
        let tabs = py.detach(move || inner.lock().map(|s| s.session_tabs()).unwrap_or(Value::Null));
        if tabs.as_array().is_none_or(|t| t.is_empty()) {
            return Ok(py.None());
        }
        Ok(pythonize::pythonize(py, &tabs)?.unbind())
    }

    /// What this request has written so far, for the chat's meta data box (ui/service.py
    /// _ext_meta): its to-do and its notes, as their files have them, and the data it scraped
    /// (its indexes, run_indexes).
    fn meta(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let read = |p: &PathBuf| std::fs::read_to_string(p).unwrap_or_default();
        let scrapes: Vec<Value> = crate::browser::controller::run_script::service::window::run_indexes()
            .into_iter()
            .map(|(id, title)| json!({"id": id, "title": title}))
            .collect();
        let meta = json!({
            "todo": read(&self.controller.todo_tracker.todo_file),
            "notes": read(&self.controller.scratchpad_service.scratchpad_file),
            "scrapes": scrapes,
        });
        Ok(pythonize::pythonize(py, &meta)?.unbind())
    }

    /// The data a saved chat scraped, from the folder its history points at: each index as
    /// `meta` gives it, with when it was stored (`at`, seconds since the epoch). For the
    /// chats saved before their meta data was (ui/service.py _ext_open).
    #[staticmethod]
    fn scrapes_of(py: Python<'_>, tool_responses: Bound<'_, PyList>) -> PyResult<Py<PyAny>> {
        let mut found: Vec<Value> = Vec::new();
        if let Some(dir) = seeded_scrapes_dir(&tool_responses) {
            let folder = dir.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            for n in 1usize.. {
                let Ok(text) = std::fs::read_to_string(dir.join(format!("{n}.json"))) else { break };
                let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
                let field = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
                let at = chrono::DateTime::parse_from_rfc3339(&field("time")).map_or(0.0, |t| t.timestamp_millis() as f64 / 1000.0);
                found.push(json!({"id": format!("{folder}/{n}"), "title": field("title"), "at": at}));
            }
        }
        Ok(pythonize::pythonize(py, &found)?.unbind())
    }

    #[getter]
    fn speed(&self) -> &str {
        &self.speed
    }

    #[getter]
    fn headless(&self) -> bool {
        self.headless
    }

    #[getter]
    fn save_conversation(&self) -> bool {
        self.save_conversation
    }

    #[getter]
    fn browser_port(&self) -> u16 {
        self.browser_port
    }

    #[getter]
    fn system_prompt(&self) -> &str {
        &self.system_prompt
    }

    /// Process a user request in an iterative loop until completion.
    /// Returns {"status", "message"}: "success" (a `done` action ran),
    /// "error" (a critical exception ended the loop), or "incomplete".
    fn process_request<'py>(
        &self,
        py: Python<'py>,
        task: Bound<'py, PyAny>,
    ) -> PyResult<Py<PyDict>> {
        let task: String = task.str()?.extract()?;
        // A run's indexes (what the agent keeps from its scrapes, the `index`
        // tool) are numbered from 1 and stored in a folder of their own,
        // AutoCua_data/scrapes/<run>/, made on the first index. Nothing of an
        // earlier run carries over.
        let scrapes_dir = crate::browser::data_root(py).ok().map(|root| {
            root.join("scrapes").join(format!(
                "{}_{}",
                chrono::Local::now().format("%Y-%m-%d_%H-%M-%S"),
                std::process::id()
            ))
        });
        crate::browser::controller::run_script::service::window::new_run(scrapes_dir);
        if let Some(defaults) = crate::browser::browser_dir(py).ok().and_then(|d| d.parent().map(|p| p.join("default_skills").join("browser"))) {
            crate::browser::controller::skills::service::new_run(&defaults.join("skills"), &defaults.join("domain_skill"));
        }

        let mut step_number: i64 = 0;
        let mut is_first_iteration = true;
        let mut am = PyList::empty(py); // assistant turns, aligned 1:1 with...
        let mut tr = PyList::empty(py); // ...per-step tool results
        let mut json_fail_count = 0i32;
        // Consecutive `reasoning`-only steps (a reminder rides on the third).
        let mut reasoning_only_count = 0i32;
        let mut final_status = "incomplete".to_string();
        let mut final_message = "Agent stopped before completing the task".to_string();

        // Runtime compression: new call invalidates any stale worker.
        self.compression.bind(py).call_method0("reset")?;

        // ---- Resumable memory seed (UI continuation) ------------------------
        let mut is_resumed = false;
        let mut original_task = task.clone();
        if let Some(prior) = &self.prior_history {
            let prior = prior.bind(py);
            let seeded = prior.call_method1("get", ("assistant_messages",))?;
            if seeded.is_truthy()? {
                let seeded_list = PyList::empty(py);
                for item in seeded.try_iter()? {
                    seeded_list.append(item?)?;
                }
                am = seeded_list;
                let prior_tools = prior.call_method1("get", ("tool_responses",))?;
                let tools_list = PyList::empty(py);
                if prior_tools.is_truthy()? {
                    for (i, item) in prior_tools.try_iter()?.enumerate() {
                        if i >= am.len() {
                            break;
                        }
                        tools_list.append(item?)?;
                    }
                }
                while tools_list.len() < am.len() {
                    tools_list.append(py.None())?;
                }
                tr = tools_list;
                // The chat's indexes come back with its history: the last
                // scrape mode's exit pointer names their folder, and the
                // files there are the list (window.rs resume).
                if let Some(dir) = seeded_scrapes_dir(&tr) {
                    crate::browser::controller::run_script::service::window::resume(dir);
                }
                // So do the skills that were loaded at its end.
                let mut results: Vec<String> = Vec::new();
                for item in tr.iter() {
                    let Ok(raw) = item.extract::<String>() else { continue };
                    results.extend(view::decode_results(&raw).iter().filter_map(|r| r["content"].as_str().map(str::to_string)));
                }
                crate::browser::controller::skills::service::resume(results.iter().map(String::as_str));
                is_resumed = true;
                is_first_iteration = false; // continuation, not a fresh dialogue
                // The chat's tabs as the last request left them: the first scan
                // brings them back (browser.rs keep_tabs).
                let tabs = prior.call_method1("get", ("tabs",))?;
                if tabs.is_truthy()? {
                    if let Ok(tabs) = pythonize::depythonize::<Value>(&tabs) {
                        if let Ok(mut inner) = self.scanner.get().inner.lock() {
                            inner.set_session_tabs(&tabs);
                        }
                    }
                }
                let prior_task = prior.call_method1("get", ("task",))?;
                if prior_task.is_truthy()? {
                    original_task = prior_task.str()?.extract()?;
                }
                // Label this run boundary: fill the terminal bridge's empty
                // tool slot with a numbered request marker.
                let last_slot_none = tr.get_item(tr.len() - 1)?.is_none();
                let last_entry: String = am.get_item(am.len() - 1)?.extract()?;
                if last_slot_none && last_entry.contains(BRIDGE_SIGNATURE) {
                    let mut n_bridges: i64 = 0;
                    for item in am.iter() {
                        let s: String = item.str()?.extract()?;
                        if s.contains(BRIDGE_SIGNATURE) {
                            n_bridges += 1;
                        }
                    }
                    let mut max_no = n_bridges;
                    for item in tr.iter() {
                        if let Ok(s) = item.cast::<PyString>() {
                            let text: String = s.extract()?;
                            for cap in re_marker_no().captures_iter(&text) {
                                if let Ok(n) = cap[1].parse::<i64>() {
                                    max_no = max_no.max(n);
                                }
                            }
                        }
                    }
                    tr.set_item(tr.len() - 1, request_marker(max_no + 1, &task))?;
                }
                if let Some(images) = &self.images {
                    images.get().resume(&am)?;
                }
                println!("Resumed memory: {} prior step(s) loaded", am.len());
            }
        }
        // A fresh chat has typed nothing yet. A continuation keeps what the
        // vault typed: Chrome stays up, so the page may still show it.
        if !is_resumed {
            crate::browser::controller::vault::service::new_run();
        }
        // ---------------------------------------------------------------------

        println!("\nProcessing with {}", self.model_name());
        self.emit_flow(py, "run_start", None); // clear + take over the demo

        // Main agent loop
        loop {
            // Check for stop signal
            if self.stop_set(py)? {
                println!("\nAgent stopped by user.");
                self.release_all_inputs()?;
                final_status = "incomplete".into();
                final_message = "Stopped by user".into();
                break;
            }

            // Apply a finished background compression: the controller splices
            // the lists IN PLACE here on the main thread. The third argument
            // was the research-digest memory index; the feature is gone, so
            // None goes in and the shifted return is ignored.
            self.compression
                .bind(py)
                .call_method1("apply_pending", (&am, &tr, py.None()))?;

            step_number += 1;

            // Max step limit - prevent infinite loops
            if step_number > 100 {
                println!("\nMax step limit reached (100). Exiting agent loop.");
                final_status = "incomplete".into();
                final_message = "Reached the 100-step limit without finishing".into();
                break;
            }

            // Scrape mode (controller/run_script): the records attached to the
            // last run_script scrape or `more` are the input, the page is not
            // read on top of them, and the schema holds the tools of the job.
            let scrape_mode = self
                .state
                .lock()
                .map(|st| st.scrape_mode)
                .unwrap_or(false);
            self.llm_manager.get().set_scrape_step(scrape_mode);

            // Tool-flow chain: announce the turn.
            self.emit_flow(py, "turn", Some(&json!({"hasImage": !scrape_mode})));

            // Assigned inside the block below on every path that survives it
            // (a scan failure or a Stop breaks the loop instead), which the
            // compiler checks — a dead default here would hide a path that
            // forgot to.
            let annotated_image_base64: Option<String>;
            let image_sent: bool;
            let formatted_element_tree: String;
            let all_tabs_text: String;

            if scrape_mode {
                println!("\n{}", "=".repeat(60));
                println!("Step {step_number}: scraping mode - no scan, no picture.");
                if self.stop_set(py)? {
                    self.release_all_inputs()?;
                    final_status = "incomplete".into();
                    final_message = "Stopped by user".into();
                    break;
                }
                let scanner = self.scanner.get();
                // No scan this step to carry the overlay or the app's picture:
                // the scrape look goes back on the page being read (a page that
                // reloaded comes back without it), and the app is handed that
                // page as it is now. Neither reaches the model.
                let _ = scanner.scrape_glow_sync(py);
                let _ = scanner.scrape_frame(py);
                self.llm_manager.get().set_dialog_step(false);
                annotated_image_base64 = None;
                image_sent = false;
                all_tabs_text = scanner.tabs(py)?;
                formatted_element_tree = scrape_mode_block();
            } else {
                println!("\n{}", "=".repeat(60));
                println!("Step {step_number}: Scanning snapshot.");
                let scanner = self.scanner.get();
                // A scan failure must not escape `process_request`. As a bare
                // `?` this returned straight out of the function, skipping
                // stop(), emit_flow("run_end"), compression.finish_run() and
                // the result dict — so the caller got an exception and NO
                // result at all, and agent_launcher has no `except` to catch
                // it. The triggers are ordinary: a screenshot timing out on a
                // self-reloading page, or a tab whose renderer will not answer.
                // Handled the same way a failing step is, so the cleanup tail
                // runs and the caller is told what happened.
                if let Err(e) = scanner.scan_elements(py) {
                    // KeyboardInterrupt / SystemExit are BaseException — let
                    // them fly, exactly as the step guard below does.
                    if !e.is_instance_of::<PyException>(py) {
                        // Past the cleanup tail: the scrape look comes off
                        // here, as stop() would have taken it off.
                        let _ = scanner.scrape_glow_off(py);
                        return Err(e);
                    }
                    let msg = py_err_str(py, &e);
                    println!("Error processing request: {msg}");
                    final_status = "error".into();
                    final_message = format!("could not read the page: {msg}");
                    break;
                }

                // Check Stop AFTER Scan
                if self.stop_set(py)? {
                    self.release_all_inputs()?;
                    final_status = "incomplete".into();
                    final_message = "Stopped by user".into();
                    break;
                }

                let (element_tree_text, img, tabs) = scanner.get_scan_data(py)?;
                // A popup (a JavaScript alert, confirm or prompt) holds the page: no tree and
                // no picture this step, the popup in their place, and the `dialog`
                // tool on offer to answer it (controller/dialog).
                let popup = scanner.dialog_view(py)?;
                self.llm_manager.get().set_dialog_step(popup.is_some());
                // Both modes send the screenshot (fast mode too, owner 2026-12-21).
                annotated_image_base64 = img;
                all_tabs_text = tabs;

                let took = format!(
                    "total time - {:.2}s",
                    scanner.last_scan_seconds(py)?
                );
                image_sent = annotated_image_base64.is_some();
                if let Some(b64) = &annotated_image_base64 {
                    println!("Image captured - annotated: {} chars ({took})", b64.len());
                } else if popup.is_some() {
                    println!("Popup open - shown in place of the scan ({took})");
                } else {
                    println!("NO IMAGE - annotated image is None! ({took})");
                }

                formatted_element_tree = match &popup {
                    Some(view) => format!("<dialog>\n{view}\n</dialog>"),
                    None => format!("<element_tree>\n{element_tree_text}\n</element_tree>"),
                };
            }

            // The steps whose screenshot has become text by now get it in the history
            // (image_to_text). `settled`: the first step still waiting for its own. The
            // waiting screenshots go out in front of the page's. A popup or a scrape read in
            // the page's place goes without them, and so does a page that brings the screens
            // of a read along: a provider takes only so many pictures.
            let mut settled = am.len();
            let mut waiting: Vec<String> = Vec::new();
            if let Some(images) = &self.images {
                (settled, waiting) = images.get().place(&am)?;
                let read = self.speed != "fast" && self.state.lock().is_ok_and(|st| !st.scrape_shots.is_empty());
                if !image_sent || read {
                    waiting.clear();
                }
            }

            // -- Live context, rebuilt fresh EVERY step ------------------------
            let todo_list = self.read_todo_from_file();
            let scratchpad_content = self.read_scratchpad_from_file();
            let (skills, domain) = skills_blocks(py, self.scanner.get());
            // Scrape mode offers no `vault`, so it lists nothing there.
            let vault = if scrape_mode { String::new() } else { vault_block(py, self.scanner.get()) };
            let state_block = [
                persistent_memory(&todo_list, &scratchpad_content, &skills, &domain, &vault),
                scraped_index_block(),
            ]
            .into_iter()
            .filter(|b| !b.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");

            let page_block = [
                all_tabs_block(&all_tabs_text),
                formatted_element_tree.clone(),
            ]
            .into_iter()
            .filter(|b| !b.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
            // A value the vault typed shows in the page it went into (the
            // field's value in the tree, a label around it, a url): it reads
            // as [vault].
            let page_block = crate::browser::controller::vault::service::hide(&page_block);

            // Construct user message based on iteration
            let mut user_message: String;
            if is_first_iteration {
                user_message = format!(
                    "<user_request>\n{task}\n</user_request>\n\n<browser_mode>\n{}\n</browser_mode>\n\n{state_block}\n\n{page_block}",
                    if self.headless { "headless" } else { "headful" }
                );
            } else {
                let request_tag = if is_resumed { "updated_user_request" } else { "user_request" };
                let base = format!("<{request_tag}>\n{task}\n</{request_tag}>");
                let mut msg = format!("{base}\n\n{state_block}\n\n{page_block}");
                if image_sent {
                    msg.push_str(&image_line(waiting.len(), "page"));
                    msg.push_str("\n\n<critical>Pure vision first: decide which element to interact with from the screenshot alone, then refer to <element_tree> for its [id].</critical>");
                }
                user_message = msg;
            }
            // Claude: the notes call and the action calls belong in ONE
            // response (see CLAUDE_BATCH_REMINDER). Last in the live message.
            if self.speed != "fast" && self.llm_manager.get().claude && !scrape_mode {
                user_message.push_str(CLAUDE_BATCH_REMINDER);
            }

            // Build the API messages as a real NATIVE dialogue. APPEND-ONLY up
            // to the first step still waiting for its screenshot's text (`cut`):
            // nothing before it is ever rewritten, so the prompt-cache prefix
            // stays valid across steps.
            let messages = PyList::empty(py);
            let sys_msg = PyDict::new(py);
            sys_msg.set_item("role", "system")?;
            sys_msg.set_item("content", &self.system_prompt)?;
            messages.append(sys_msg)?;

            if !am.is_empty() {
                let opening = PyDict::new(py);
                opening.set_item("role", "user")?;
                opening.set_item("content", request_marker(1, &original_task))?;
                messages.append(opening)?;
            }

            let n_hist = am.len();
            let mut cut = 0;
            for i in 0..n_hist {
                if i == settled {
                    cut = messages.len();
                }
                let is_recent = i == n_hist - 1;
                let step_msg: String = am.get_item(i)?.str()?.extract()?;
                let step = view::decode_step(&step_msg);
                let has_calls = matches!(&step.tool_calls, Value::Array(a) if !a.is_empty());
                let native = has_calls || view::looks_native(&step_msg);
                let asst = PyDict::new(py);
                asst.set_item("role", "assistant")?;
                if native {
                    asst.set_item("content", &step.content)?;
                    if has_calls {
                        asst.set_item("tool_calls", pythonize::pythonize(py, &step.tool_calls)?)?;
                    }
                    if truthy(&step.meta) {
                        // The provider's OWN metadata for this turn — the
                        // provider translates it back into its dialect.
                        asst.set_item("provider_meta", pythonize::pythonize(py, &step.meta)?)?;
                    }
                    // What its screenshot showed, in front of its calls (image_to_text).
                    into_turn(&step_msg, &asst)?;
                } else {
                    // Legacy step: keep the old trim for older entries.
                    let ended = if self.speed == "fast" { previous_run(&step_msg) } else { None };
                    let content = match ended {
                        Some(ended) => ended,
                        None if is_recent => step_msg.clone(),
                        None => trim_history_entry(&step_msg),
                    };
                    asst.set_item("content", content)?;
                }
                messages.append(asst)?;

                if i < tr.len() {
                    let slot = tr.get_item(i)?;
                    if slot.is_truthy()? {
                        let slot_str: String = slot.str()?.extract()?;
                        for result in view::decode_results(&slot_str) {
                            messages.append(pythonize::pythonize(py, &result)?)?;
                        }
                    }
                }
            }

            if settled == n_hist {
                cut = messages.len();
            }
            place_skills(&messages)?;

            let live = PyDict::new(py);
            live.set_item("role", "user")?;
            live.set_item("content", &user_message)?;
            messages.append(live)?;

            // Capture the exact payload for the debug memory log.
            self.state.lock().unwrap().last_messages = messages.clone().into_any().unbind();

            // Prompt caching: the newest PERSISTENT turn is marked (image_to_text).
            mark(self.llm_manager.get(), &messages, cut)?;

            // ---- The guarded section (Python's outer try) --------------------
            let mut step_ctx: Option<StepCtx> = None;
            let outcome = self.run_step(
                py,
                &task,
                &original_task,
                &messages,
                &am,
                &tr,
                &mut step_number,
                &mut is_first_iteration,
                &mut json_fail_count,
                &mut reasoning_only_count,
                image_sent,
                annotated_image_base64.as_deref(),
                &formatted_element_tree,
                waiting,
                settled,
                &mut step_ctx,
                &mut final_status,
                &mut final_message,
            );

            match outcome {
                Ok(Flow::Continue) => continue,
                Ok(Flow::Break) => break,
                Err(e) => {
                    // KeyboardInterrupt / SystemExit are BaseException, not
                    // Exception — Python's `except Exception` lets them fly.
                    if !e.is_instance_of::<PyException>(py) {
                        // Past the cleanup tail: a Ctrl+C in scraping mode
                        // takes the scrape look off here, as stop() would.
                        let _ = self.scanner.get().scrape_glow_off(py);
                        return Err(e);
                    }
                    let msg = py_err_str(py, &e);
                    println!("Error processing request: {msg}");
                    // Same pairing guarantee for a failure ANYWHERE in the
                    // step (the NameError guard in Python = ctx presence here).
                    if let Some(ctx) = &step_ctx {
                        close_pairing(&tr, &ctx.calls, &ctx.note_results, &ctx.reject_results, &format!("error: {msg}"))?;
                    }
                    final_status = "error".into();
                    final_message = msg;
                    break;
                }
            }
        }

        // Cleanup: close the scanner subprocess. Chrome deliberately stays up.
        let _ = self.scanner.get().stop(py);

        if final_status == "error" {
            self.emit_flow(py, "error", Some(&json!({"text": "llm service not responding"})));
        } else if final_status == "incomplete" && final_message.to_lowercase().contains("stop") {
            self.emit_flow(py, "error", Some(&json!({"text": "agent interrupted"})));
        }
        self.emit_flow(py, "run_end", None);

        // The run is over, however it ended: the last screenshots still become
        // text. A chat's owner has its end on screen first and calls `finish`
        // itself (ui/service.py). Nobody reads a sub-agent's history after it.
        if let (Some(images), false) = (&self.images, self.chat || self.single_tab) {
            images.get().finish(py, &am)?;
        }

        // Compression still pending at run end — result discarded; make sure
        // the indicator stops.
        self.compression.bind(py).call_method0("finish_run")?;

        {
            let mut state = self.state.lock().unwrap();
            state.assistant_messages = am.into_any().unbind();
            state.tool_responses = tr.into_any().unbind();
        }

        let out = PyDict::new(py);
        out.set_item("status", final_status)?;
        out.set_item("message", final_message)?;
        Ok(out.unbind())
    }
}

impl AgentService {
    /// One step's guarded section — everything inside Python's outer `try`.
    #[allow(clippy::too_many_arguments)]
    fn run_step<'py>(
        &self,
        py: Python<'py>,
        task: &str,
        original_task: &str,
        messages: &Bound<'py, PyList>,
        am: &Bound<'py, PyList>,
        tr: &Bound<'py, PyList>,
        step_number: &mut i64,
        is_first_iteration: &mut bool,
        json_fail_count: &mut i32,
        reasoning_only_count: &mut i32,
        image_sent: bool,
        annotated_image_base64: Option<&str>,
        formatted_element_tree: &str,
        waiting: Vec<String>,
        settled: usize,
        step_ctx: &mut Option<StepCtx>,
        final_status: &mut String,
        final_message: &mut String,
    ) -> PyResult<Flow> {
        if image_sent {
            println!("Screenshot sent to LLM (annotated)");
        }

        // Check Stop BEFORE LLM
        if self.stop_set(py)? {
            *final_status = "incomplete".into();
            *final_message = "Stopped by user".into();
            return Ok(Flow::Break);
        }

        // Get raw response from LLM - pass annotated image. The HTTP round
        // trip runs without the GIL, like Python's requests did.
        let msgs: Vec<Value> = match pythonize::depythonize(messages.as_any())? {
            Value::Array(a) => a,
            other => vec![other],
        };
        let core = self.llm_manager.get();
        // The screens the last scrape read covered go with this input, once,
        // after the page's own screenshot (run_script window.rs). Fast mode
        // sends the page's screenshot alone.
        let scrape_shots: Vec<String> = self
            .state
            .lock()
            .map(|mut st| std::mem::take(&mut st.scrape_shots))
            .unwrap_or_default();
        // The screenshots still without their text come first (image_to_text).
        if !waiting.is_empty() {
            println!("{} earlier screenshot(s) sent along, their text is not written yet", waiting.len());
        }
        let mut shots = waiting;
        shots.extend(annotated_image_base64.map(str::to_string));
        if self.speed != "fast" && !scrape_shots.is_empty() {
            println!("{} screenshot(s) of the scrape read sent to LLM", scrape_shots.len());
            shots.extend(scrape_shots);
        }
        // The small agent reads the page's screenshot and element tree at the same time.
        if let Some(images) = &self.images {
            let page = self.scanner.get();
            let (url, scale) = (page.current_url(py)?, page.dpr(py)?);
            images.get().start(py, *step_number, annotated_image_base64, task, &url, formatted_element_tree, scale);
        }
        let Some(outcome) = self.send_or_stop(py, msgs, shots)? else {
            println!("\nAgent stopped by user (model call let go).");
            self.release_all_inputs()?;
            *final_status = "incomplete".into();
            *final_message = "Stopped by user".into();
            return Ok(Flow::Break);
        };
        let raw_response: Value = match outcome {
            crate::browser::tool_registry::service::SendOutcome::Native(v) => v,
            crate::browser::tool_registry::service::SendOutcome::Text(s) => Value::String(s),
        };

        // Memory bar: forward this call's exact token usage.
        if let Some(cb) = &self.token_callback {
            let usage = pythonize::pythonize(py, &core.last_usage_value())?;
            let _ = cb.call1(py, (usage,));
        }

        // CRITICAL Check Stop AFTER LLM (discards result if stopped while waiting)
        if self.stop_set(py)? {
            println!("\nAgent stopped by user (response discarded).");
            self.release_all_inputs()?;
            *final_status = "incomplete".into();
            *final_message = "Stopped by user".into();
            return Ok(Flow::Break);
        }

        // Runtime compression trigger: context size is fresh in last_usage.
        // Not from inside scrape mode: the mode's steps leave the history at
        // the exit (retire_scrape_mode), and a splice there would move the
        // mode's start. Only the steps up to `settled`: one still waiting for
        // its screenshot's text would be compressed without it.
        if !self.state.lock().map(|st| st.scrape_mode).unwrap_or(false) {
            self.skills_do_not_count(py)?;
            let done = (am.get_slice(0, settled), tr.get_slice(0, settled), original_task);
            self.compression.bind(py).call_method1("maybe_trigger", done)?;
        }

        println!("LLM response received");

        // Save raw response before any parsing (for debugging).
        if self.save_conversation {
            let raw_text = match &raw_response {
                Value::Object(_) => view::dumps_pretty(&raw_response),
                other => view::py_str_of(other),
            };
            self.save_raw_response(&raw_text, *step_number);
        }

        // NATIVE TOOL CALLING: convert the model's own calls into the same
        // [{type, ...}] action dicts route_action has always consumed.
        // Where this mode's notes live. Quality: on the `reasoning` tool
        // (thinking optional, memory + next_goal every step), action tools
        // carry only their own fields. Fast: on the `memory` tool, one text.
        // A Claude model in quality mode: `agent_memory`, memory + next_goal
        // every step and no thinking field at all.
        let fast = self.speed == "fast";
        let claude = !fast && self.llm_manager.get().claude;
        // Scraping mode has no notes tool and a short registry of its own.
        let in_scrape_mode = self.state.lock().map(|st| st.scrape_mode).unwrap_or(false);
        let track_params: &[(String, String)] = if in_scrape_mode {
            &[]
        } else if fast {
            crate::browser::tool_registry::service::main_memory_fields_fast()
        } else if claude {
            crate::browser::tool_registry::service::claude_reasoning_fields()
        } else {
            crate::browser::tool_registry::service::main_reasoning_fields()
        };
        let names = if in_scrape_mode {
            crate::browser::tool_registry::service::scrape_mode_names()
        } else if fast {
            crate::browser::tool_registry::service::main_tool_names_fast()
        } else if claude {
            crate::browser::tool_registry::service::main_tool_names_claude()
        } else {
            crate::browser::tool_registry::service::main_tool_names()
        };
        let (actions_val, calls, rejects, track_vec) =
            crate::browser::tool_registry::service::tool_calls_to_steps(
                raw_response.get("tool_calls").unwrap_or(&Value::Null),
                track_params,
                names,
            );
        let track: Map<String, Value> = track_vec
            .into_iter()
            .map(|(k, v)| (k, Value::String(v)))
            .collect();
        let resp_text: String = raw_response
            .get("text")
            .filter(|v| truthy(v))
            .map(|v| view::py_str_of(v).trim().to_string())
            .unwrap_or_default();
        let provider_meta: Option<Value> = raw_response.get("provider_meta").cloned();

        // The notes call (`reasoning` in quality mode, `memory` in fast) is
        // the step's notes, not an action: pull it out before routing (the controller has no handler
        // for it) but keep it in `replay_calls`, which is what the assistant
        // turn replays - and what Gemini's thought signature binds to. Each
        // note call is answered with the bare REASONING_RESULT; the snapshot
        // and the compression dump hide it.
        let notes_tool = if in_scrape_mode {
            ""
        } else if fast {
            "memory"
        } else if claude {
            "agent_memory"
        } else {
            "reasoning"
        };
        let is_note = |a: &Value| a.get("type").and_then(Value::as_str) == Some(notes_tool);
        let note_ids: Vec<Value> = actions_val
            .iter()
            .zip(calls.iter())
            .filter(|(a, _)| is_note(a))
            .map(|(_, c)| c["id"].clone())
            .collect();
        let mut note_results: Vec<Value> = note_ids
            .iter()
            .map(|id| json!({"tool_call_id": id, "content": view::REASONING_RESULT}))
            .collect();
        let replay_calls: Vec<Value> = calls.clone();
        let (actions_val, calls): (Vec<Value>, Vec<Value>) = actions_val
            .into_iter()
            .zip(calls)
            .filter(|(a, _)| !is_note(a))
            .unzip();

        // Backstop for an `async_tools` model (Astra): with every tool async,
        // nothing stops it from bundling `done` after this turn's actions,
        // whose results it has not seen. Such a `done` is dropped from the
        // batch and answered with an error result: the actions run, the
        // replay stays complete (the call is already in replay_calls) and
        // the model calls `done` alone once it has verified them. No other
        // model enters this branch.
        let mut extra_results: Vec<Value> = Vec::new();
        let is_done = |a: &Value| a.get("type").and_then(Value::as_str) == Some("done");
        let (actions_val, calls): (Vec<Value>, Vec<Value>) = if self.llm_manager.get().async_tools()
            && actions_val.len() + rejects.len() > 1
            && actions_val.iter().any(|a| is_done(a))
        {
            let mut kept_actions = Vec::new();
            let mut kept_calls = Vec::new();
            for (a, c) in actions_val.into_iter().zip(calls) {
                if is_done(&a) {
                    println!("`done` bundled with other actions: ignored, it must be the only call of its turn");
                    extra_results.push(json!({
                        "tool_call_id": c["id"].clone(),
                        "content": "error: done ignored, it must be the only call of its turn. This turn's other actions ran; verify them on the next input, then call done alone.",
                    }));
                } else {
                    kept_actions.push(a);
                    kept_calls.push(c);
                }
            }
            (kept_actions, kept_calls)
        } else {
            (actions_val, calls)
        };

        if actions_val.is_empty() && rejects.is_empty() && !note_ids.is_empty() {
            // A reasoning-only step: the model chose to think before acting.
            // Accepted as a normal step (it costs a fresh scan, so only a RUN
            // of them is bounded: from the third in a row the result carries
            // a reminder).
            *reasoning_only_count += 1;
            // An `async_tools` model that never acts is the route having
            // dropped the async flags (one call per turn again): the
            // reminder cannot help it, so the run stops at six instead of
            // scanning to the step cap.
            if self.llm_manager.get().async_tools() && *reasoning_only_count >= 6 {
                *final_status = "incomplete".into();
                *final_message = format!(
                    "{} steps in a row without an action on an async-tools model: the route dropped the async tool flags (see the raw responses), so the model can only emit one call per turn.",
                    reasoning_only_count
                );
                return Ok(Flow::Break);
            }
            if *reasoning_only_count >= 3 {
                let reminder = view::dumps_pretty(&json!({
                    "status": "success",
                    "action": notes_tool,
                    "message": format!(
                        "{} steps in a row without an action: call a tool that does the work in this turn.",
                        reasoning_only_count
                    ),
                }));
                note_results = note_ids
                    .iter()
                    .map(|id| json!({"tool_call_id": id, "content": reminder}))
                    .collect();
            }
            let wired = view::wire_calls_from(&replay_calls)
                .map_err(|k| pyo3::exceptions::PyKeyError::new_err(k.to_string()))?;
            let normalized =
                view::encode_step(&resp_text, &Value::Array(wired), provider_meta.as_ref());
            // Only the fields this mode carries (fast has `memory` alone,
            // Claude's `agent_memory` has no thinking).
            let mut display = Map::new();
            let mut thinking: Option<String> = None;
            if let Some(t) = track.get("thinking") {
                let value = if truthy(t) {
                    py_str_of_value(t)
                } else if !resp_text.is_empty() {
                    resp_text.clone()
                } else {
                    view::SKIPPED_THINKING.to_string()
                };
                thinking = Some(value.clone());
                display.insert("thinking".into(), Value::String(value));
            }
            if let Some(m) = track.get("memory") {
                display.insert("memory".into(), m.clone());
            }
            let next_goal = track.get("next_goal").cloned().unwrap_or_else(|| json!(""));
            if track.contains_key("next_goal") {
                display.insert("next_goal".into(), next_goal.clone());
            }
            display.insert("action".into(), json!([]));
            let display_payload = view::dumps_pretty(&Value::Object(display));
            // The cursor bubble: this is the step where the thinking is the
            // point, so show it; fall back to the plain "Doing" line.
            let say = match &thinking {
                Some(t) if t != view::SKIPPED_THINKING => t.clone(),
                _ => py_str_of_value(&next_goal).trim().to_string(),
            };
            if !say.is_empty() {
                let _ = self.scanner.get().cursor_say(py, &say);
            }
            self.save_conversation_files(py, messages, &display_payload, image_sent, *step_number);
            am.append(&normalized)?;
            self.tie_image_text(am, &replay_calls)?;
            tr.append(view::encode_results(&note_results))?;
            println!("{}", view::format_response_impl(&display_payload, true));
            if let Some(cb) = &self.text_callback {
                cb.call1(py, (view::format_response_impl(&display_payload, false),))?;
            }
            self.emit_flow(py, "received", Some(&json!({"tools": []})));
            *is_first_iteration = false;
            return Ok(Flow::Continue);
        }

        if actions_val.is_empty() && rejects.is_empty() {
            // REPAIR, not exit: a message with NO tool calls is always a
            // dropped-calls mistake. Keep the turn, answer it with a
            // reminder, and let the model continue.
            *json_fail_count += 1;
            if !resp_text.is_empty() {
                println!(
                    "message had no tool calls - asking the model to act ({}/3)",
                    json_fail_count
                );
                if *json_fail_count >= 3 {
                    *final_status = "incomplete".into();
                    *final_message =
                        "Model kept responding without calling any tool (3 consecutive turns)"
                            .into();
                    return Ok(Flow::Break);
                }
                let normalized =
                    view::encode_step(&resp_text, &json!([]), provider_meta.as_ref());
                // snapshot shows the prose the model wrote, not the codec JSON
                self.save_conversation_files(py, messages, &resp_text, image_sent, *step_number);
                am.append(&normalized)?;
                self.tie_image_text(am, &[])?;
                // No tool ran, so this is no tool result: a reminder to send
                // the text again in the right tool.
                tr.append(crate::no_tool_reminder("done"))?;
                *is_first_iteration = false;
                return Ok(Flow::Continue);
            }
            // Genuinely empty turn (no text, no calls) - retry the step.
            println!("empty response from the model - retrying ({}/3)", json_fail_count);
            if *json_fail_count >= 3 {
                *final_status = "incomplete".into();
                *final_message =
                    "Could not get a valid model response (3 consecutive failures)".into();
                return Ok(Flow::Break);
            }
            *step_number -= 1;
            return Ok(Flow::Continue);
        }

        // Reset the strike counter only on a turn that actually ROUTED
        // something — a turn made entirely of rejects reaches here too.
        if !actions_val.is_empty() {
            *json_fail_count = 0;
            *reasoning_only_count = 0;
        }

        // The assistant turn EXACTLY as the model produced it — the
        // `reasoning` call and REJECTED calls included, so every result
        // written below pairs with a call.
        let mut all_calls = replay_calls.clone();
        all_calls.extend(rejects.iter().cloned());
        let wired = view::wire_calls_from(&all_calls)
            .map_err(|k| pyo3::exceptions::PyKeyError::new_err(k.to_string()))?;
        let normalized =
            view::encode_step(&resp_text, &Value::Array(wired), provider_meta.as_ref());

        // Display payload — the four-block view the terminal print, the
        // frontend text stream and the tool-icon chain read.
        let mut display = Map::new();
        // A turn without its notes call (`done`) shows no empty fields.
        let noted = track.values().any(truthy);
        if let Some(t) = track.get("thinking") {
            let value = if truthy(t) {
                t.clone()
            } else if !resp_text.is_empty() || !noted {
                Value::String(resp_text.clone())
            } else {
                Value::String(view::SKIPPED_THINKING.to_string())
            };
            if truthy(&value) {
                display.insert("thinking".into(), value);
            }
        }
        if let Some(m) = track.get("memory").filter(|_| noted) {
            display.insert("memory".into(), m.clone());
        }
        if let Some(g) = track.get("next_goal").filter(|_| noted) {
            display.insert("next_goal".into(), g.clone());
        }
        display.insert("action".into(), Value::Array(actions_val.clone()));

        // Tell the browser's cursor what this step is about, so a human
        // watching the page sees the reasoning rather than just the clicks.
        //
        // `thinking` is the real article but it is only filled on FULL steps —
        // a route step omits it and the display shows "skipped", which is most
        // steps; Claude's `agent_memory` has no thinking field at all. `next_goal`
        // carries a plain "Doing: ..." line on every single step, so it is what
        // the bubble falls back to. Without the fallback the bubble would be
        // silent for long stretches of a run that is very much still happening.
        let say = {
            let block = |k: &str| -> String {
                display
                    .get(k)
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string()
            };
            let thinking = block("thinking");
            if !thinking.is_empty() && thinking != view::SKIPPED_THINKING {
                thinking
            } else {
                block("next_goal")
            }
        };
        if !say.is_empty() {
            // Best-effort, and swallowed on failure: this is commentary on the
            // step, never a reason to fail one.
            let _ = self.scanner.get().cursor_say(py, &say);
        }

        let display_payload = view::dumps_pretty(&Value::Object(display));

        // Save a faithful snapshot of the EXACT payload sent this step.
        self.save_conversation_files(py, messages, &display_payload, image_sent, *step_number);

        // Record the turn with an empty result slot, backfilled after routing.
        am.append(&normalized)?;
        self.tie_image_text(am, &all_calls)?;
        tr.append(py.None())?;

        // A call naming a tool that doesn't exist is answered with an error
        // result instead of being dropped.
        let mut reject_results: Vec<Value> = rejects
            .iter()
            .map(|r| {
                json!({
                    "tool_call_id": r["id"].clone(),
                    "content": format!("error: {}", py_str_of_value(&r["error"])),
                })
            })
            .collect();
        reject_results.extend(extra_results);

        *step_ctx = Some(StepCtx {
            calls: calls.clone(),
            note_results: note_results.clone(),
            reject_results: reject_results.clone(),
        });

        // Format the response with emojis for console output.
        let formatted_response = view::format_response_impl(&display_payload, true);
        println!("{formatted_response}");

        // Send to frontend if callback exists (omit action from stream).
        // Deliberately UNGUARDED, like the Python original: an exception here
        // lands in the outer error handler.
        if let Some(cb) = &self.text_callback {
            cb.call1(py, (view::format_response_impl(&display_payload, false),))?;
        }

        // Tool-flow chain: the packet arrived.
        self.emit_flow(
            py,
            "received",
            Some(&json!({"tools": view::extract_tools_impl(&display_payload)})),
        );

        if !rejects.is_empty() {
            for r in &rejects {
                println!(
                    "invalid tool call '{}' - error returned to the model",
                    py_str_of_value(&r["name"])
                );
            }
            if actions_val.is_empty() {
                // Nothing valid to route — counts as the SAME strike.
                *json_fail_count += 1;
                let mut only_rejects: Vec<Value> = note_results.clone();
                only_rejects.extend(reject_results.iter().cloned());
                tr.set_item(tr.len() - 1, view::encode_results(&only_rejects))?;
                println!("no valid tool call this turn ({}/3)", json_fail_count);
                if *json_fail_count >= 3 {
                    *final_status = "incomplete".into();
                    *final_message =
                        "Model kept sending invalid tool calls (3 consecutive turns)".into();
                    return Ok(Flow::Break);
                }
                *is_first_iteration = false;
                return Ok(Flow::Continue);
            }
        }

        // ---- Inner try: execute the actions ---------------------------------
        let inner: PyResult<Flow> = (|| {
            // Check Stop BEFORE Action - NOTHING ran this step, so discard
            // the turn instead of saving a result for a call that never ran.
            if self.stop_set(py)? {
                discard_step(am, tr, &normalized)?;
                println!("\nAgent stopped by user (step discarded - no action ran).");
                *final_status = "incomplete".into();
                *final_message = "Stopped by user".into();
                return Ok(Flow::Break);
            }

            println!("\nExecuting action...");

            // Pass elements mapping to controller
            let (elements_mapping, app_name) = {
                let inner = self.scanner.get().inner.clone();
                let guard = inner.lock().map_err(|_| {
                    pyo3::exceptions::PyRuntimeError::new_err(
                        "scanner state poisoned by an earlier panic",
                    )
                })?;
                (guard.mapping.clone(), guard.application_name())
            };
            // In scraping mode there was no scan, so no [id] is valid: the
            // controller gets an empty map and refuses them as it refuses any
            // id that is not in the tree.
            if in_scrape_mode {
                self.controller.set_elements(Map::new(), &app_name);
            } else {
                self.controller.set_elements(elements_mapping, &app_name);
            }

            // Send action to controller.
            let action_result: Value = self
                .controller
                .route_action(py, &Value::Array(actions_val.clone()))?;
            // The pictures a scrape read took this step go with the next
            // input; a step without a read leaves none (run_script window.rs).
            let shots = crate::browser::controller::run_script::service::window::take_shots();
            if let Ok(mut st) = self.state.lock() {
                st.scrape_shots = shots;
            }

            // Check if action was stopped mid-execution — the actions DID
            // partially run, so record what the controller returned.
            if action_result.get("status").and_then(Value::as_str) == Some("stopped") {
                println!("\nAgent stopped by user (action interrupted).");
                pair_results(tr, &calls, &note_results, &reject_results, &action_result)?;
                *final_status = "incomplete".into();
                *final_message = "Stopped by user".into();
                return Ok(Flow::Break);
            }

            // Check if task completed (done action was executed)
            if action_result.get("action").and_then(Value::as_str) == Some("done") {
                let summary = action_result
                    .get("summary")
                    .map(py_str_of_value)
                    .unwrap_or_else(|| "Task completed".to_string());
                println!("\nTask Complete: {summary}");
                println!("Agent has finished all tasks. Exiting loop.");
                pair_results(tr, &calls, &note_results, &reject_results, &action_result)?;
                *final_status = "success".into();
                *final_message = summary;
                return Ok(Flow::Break);
            }

            // Preserve this step's results as role:"tool" turns keyed to the
            // calls that produced them.
            pair_results(tr, &calls, &note_results, &reject_results, &action_result)?;

            // A run_script scrape or `more` brought records: scrape mode from
            // the next step. `exit_scrape_mode` ran: back to the page, and the
            // mode's steps leave the history.
            let entered = called_scrape(&action_result);
            let left = called_exit(&action_result);
            if entered || left {
                if let Ok(mut st) = self.state.lock() {
                    st.scrape_mode = entered && !left;
                    if entered && st.scrape_start.is_none() {
                        st.scrape_start = Some(am.len() - 1);
                        crate::browser::controller::run_script::service::window::mark_mode_start();
                        // A compression still in flight would land inside the
                        // mode and move this start: dropped; the next trigger
                        // comes after the exit.
                        self.compression.bind(py).call_method0("reset")?;
                    }
                    if entered {
                        // The mode's rules: the agent may remove them after.
                        crate::browser::controller::skills::service::load_named(
                            crate::browser::controller::skills::service::SCRAPING_SKILL,
                        );
                    }
                }
            }
            if left {
                let retire = self.state.lock().ok().and_then(|mut st| st.scrape_start.take());
                if let Some(start) = retire {
                    let retired = am.len().saturating_sub(start + 1);
                    retire_scrape_mode(am, tr, start)?;
                    let stored = crate::browser::controller::run_script::service::window::mode_indexes();
                    point_scrape_at_indexes(tr, start, &stored)?;
                    println!(
                        "Scraping mode left: {retired} step(s) retired from the history, {} index(es) stored.",
                        stored.len()
                    );
                }
            }
            // The scrape look follows the mode: a run_script scrape put it on
            // the page (controller/run_script), and it comes off here when
            // this step leaves the mode off, because exit_scrape_mode ran,
            // rather than at the next scan.
            if !self.state.lock().map(|st| st.scrape_mode).unwrap_or(false) {
                let _ = self.scanner.get().scrape_glow_off(py);
            }

            // No fixed pause between an action and the next scan — the PAGE
            // is waited for, twice over: the controller settles after every
            // page action (DOM and animations quiet, route_action), and the
            // scanner settles on network quiet. An explicit `wait` is honoured:
            // one that ENDS a batch is slept here, before the scan; one in
            // the middle of a batch was already slept in place by the
            // controller, between the actions it separates (route_action),
            // so only the last result counts here.
            let mut wait_value: Option<Value> = None;
            if action_result.get("tool").and_then(Value::as_str) == Some("wait") {
                wait_value = Some(action_result.get("duration").cloned().unwrap_or(json!(0.0)));
            } else if action_result.get("action").and_then(Value::as_str) == Some("multiple") {
                if let Some(Value::Array(results)) = action_result.get("results") {
                    if let Some(result) = results.last() {
                        if result.get("tool").and_then(Value::as_str) == Some("wait") {
                            wait_value =
                                Some(result.get("duration").cloned().unwrap_or(json!(0.0)));
                        }
                    }
                }
            }
            let wait_time = wait_value
                .as_ref()
                .and_then(Value::as_f64)
                .unwrap_or(0.0);

            if wait_time > 0.0 {
                println!(
                    "Waiting {}s (requested) before next scan...",
                    py_str_of_value(wait_value.as_ref().unwrap())
                );
                let mut elapsed = 0.0f64;
                while elapsed < wait_time {
                    if self.stop_set(py)? {
                        break;
                    }
                    let chunk = (wait_time - elapsed).min(0.5).max(0.0);
                    py.detach(|| std::thread::sleep(Duration::from_secs_f64(chunk)));
                    elapsed += 0.5;
                }
            }

            // Print action result
            if action_result.get("status").and_then(Value::as_str) == Some("success") {
                println!("Action executed successfully");
                match action_result.get("action").and_then(Value::as_str) {
                    Some("todo_created") => println!("Todo list created"),
                    Some("todo_updated") => println!("Todo task marked complete"),
                    Some("todo_rewritten") => println!("Todo line replaced or removed"),
                    _ => {}
                }
            } else {
                // A batch envelope carries no message of its own: name the
                // call that failed and what it said.
                let failed = action_result.get("results").and_then(Value::as_array).and_then(|rs| {
                    rs.iter()
                        .find(|r| r.get("status").and_then(Value::as_str) != Some("success"))
                        .map(|r| {
                            format!(
                                "{}: {}",
                                r.get("tool").and_then(Value::as_str).unwrap_or("call"),
                                r.get("message").map(py_str_of_value).unwrap_or_default()
                            )
                        })
                });
                let msg = failed.or_else(|| action_result.get("message").map(py_str_of_value)).unwrap_or_else(|| {
                    format!("no message in the result: {}", action_result.to_string().chars().take(300).collect::<String>())
                });
                println!("Action result: {msg}");
            }

            *is_first_iteration = false;
            Ok(Flow::Continue)
        })();

        match inner {
            Ok(flow) => Ok(flow),
            Err(e) => {
                if !e.is_instance_of::<PyException>(py) {
                    return Err(e); // BaseException — fly past both handlers
                }
                let msg = py_err_str(py, &e);
                println!("Error processing action: {msg}");
                // The step died mid-flight: record the error against every
                // call so the saved chat never carries a dangling tool call.
                close_pairing(tr, &calls, &note_results, &reject_results, &format!("error: {msg}"))?;
                *is_first_iteration = false;
                Ok(Flow::Continue)
            }
        }
    }
}

/// Python `str()` of a JSON value (module-local alias of view's helper).
fn py_str_of_value(v: &Value) -> String {
    view::py_str_of(v)
}

