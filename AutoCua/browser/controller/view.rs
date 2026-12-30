//! route_action — the browser agent's hands.
//!
//! Takes the `[{type, ...}]` action dicts the model's native tool calls were
//! converted into, and carries each one out. Return shapes are NOT free-form:
//! the agent loop keys on specific fields, so they are fixed contracts —
//!
//!     done        -> {"action": "done", "summary": ...}      ends the loop
//!     wait        -> {"tool": "wait", "duration": N}          sets the inter-step delay
//!     todo_list   -> {"action": "todo_created"}
//!     update_todo -> {"action": "todo_updated"}
//!     rewrite_todo -> {"action": "todo_rewritten"}
//!     a batch     -> {"action": "multiple", "results": [...]} one entry PER action,
//!                                                             in order, so the loop can
//!                                                             pair each result to the
//!                                                             tool call that produced it
//!
//! That last one is load-bearing: `_pair_results` in the agent only pairs
//! per-call when len(results) == len(calls), so every action must contribute
//! exactly one result, failures included.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use pyo3::prelude::*;
use serde_json::{json, Map, Value};

use super::service::{ActErr, ControllerService};
use super::{
    click, dialog, done, ground, input, keyboard, run_script, scratchpad, scroll, skills, tab, todo_tracker, vault,
    wait,
};
use crate::browser::connector::{truthy, web_store_url, BrowserScanner, Cdp, ScannerInner, WEB_STORE_BLOCKED};
use crate::browser::agent::main_driver::view::py_str_of;

/// The page actions a popup (a JavaScript alert, confirm or prompt) holding the
/// current tab freezes (see `one`). run_script
/// is not here: it can name another tab, and one into a held tab is refused below it.
const HELD_BY_POPUP: [&str; 11] = [
    "click", "hold_click", "ground_click", "ground_drag", "input", "vault", "keyboard", "scroll", "update_tab",
    "navigate_tab", "more",
];

/// The page actions refused on a tab that is on the Chrome Web Store (see `one`); the
/// tab tools are how it is left.
const ON_THE_PAGE: [&str; 8] =
    ["click", "hold_click", "ground_click", "ground_drag", "input", "vault", "keyboard", "scroll"];

/// The watchdog (`ControllerView::watch`): a move smaller than this is rounding,
/// not a move (CSS px).
const MOVED_PX: f64 = 1.5;

/// The page's name for the watchdog's notes, made once per run: no page can look
/// for a fixed one.
pub(super) fn watch_key() -> &'static str {
    static KEY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    KEY.get_or_init(|| {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        format!("_{:x}", t ^ ((std::process::id() as u128) << 64))
    })
}

/// tools.js toolsWatchPage, the same function (keep the two alike): the watchdog's side in
/// the page, for Chrome's CDP. What it does is said there.
const WATCH_PAGE: &str = r#"function toolsWatchPage(key, op, arg) {
  function origin(f) {
    var b = f.getBoundingClientRect(), s = f.ownerDocument.defaultView.getComputedStyle(f);
    return [b.left + f.clientLeft + (parseFloat(s.paddingLeft) || 0), b.top + f.clientTop + (parseFloat(s.paddingTop) || 0)];
  }
  function where(el) {
    var b = el.getBoundingClientRect();
    if (!b.width && !b.height) return null;
    var x = b.left, y = b.top, w = el.ownerDocument.defaultView, f;
    for (var k = 0; w && k < 10; k++) {
      try { f = w.frameElement; } catch (e) { f = null; }
      if (!f) break;
      var o = origin(f);
      x += o[0]; y += o[1];
      w = f.ownerDocument.defaultView;
    }
    return [x, y];
  }
  function placeOf(w) {
    var path = [];
    try {
      while (w !== w.parent) {
        var up = w.parent, i = 0;
        while (i < up.frames.length && up.frames[i] !== w) i++;
        path.unshift(i);
        w = up;
      }
    } catch (e) {
      return null;
    }
    return path.join(".");
  }
  if (op === "follow") {
    var m = window[key], out = {};
    for (var j = 0; j < arg.length; j++) {
      var e = m && m[arg[j]];
      if (!e) continue;
      var now = e[0].isConnected ? where(e[0]) : null;
      out[arg[j]] = now ? [now[0] - e[1], now[1] - e[2]] : null;
    }
    return out;
  }
  if (op === "frame") {
    var me = placeOf(window), mine = [];
    for (var q = 0; q < arg.length; q++) if (arg[q][0] === me) mine = mine.concat(arg[q][1]);
    if (!mine.length) return null;
    arg = mine;
  }
  var store = Object.create(null), found = [], deeper = [], frames = [];
  for (var i = 0; i < arg.length; i++) {
    var id = String(arg[i][0]), x = arg[i][1], y = arg[i][2], d = document, el = null;
    for (var depth = 0; depth < 10; depth++) {
      var hit = d.elementFromPoint(x, y);
      for (var s = 0; hit && hit.shadowRoot && s < 30; s++) {
        var inner = hit.shadowRoot.elementFromPoint(x, y);
        if (!inner || inner === hit) break;
        hit = inner;
      }
      if (!hit) break;
      el = hit;
      if (el.tagName !== "IFRAME" && el.tagName !== "FRAME") break;
      var o = origin(el), cd = null;
      try { cd = el.contentDocument; } catch (e2) {}
      x -= o[0]; y -= o[1];
      if (cd) { d = cd; continue; }
      var place = placeOf(el.contentWindow);
      if (place !== null) { deeper.push([place, [[id, x, y]], frames.length]); frames.push(el); }
      break;
    }
    var p = el && where(el);
    if (p) { store[id] = [el, p[0], p[1]]; found.push(id); }
  }
  Object.defineProperty(window, key, { value: store, configurable: true, writable: true });
  Object.defineProperty(window, key + "f", { value: frames, configurable: true, writable: true });
  return { found: found, deeper: deeper };
}"#;

/// WATCH_PAGE as one expression: `op` with `arg`, under this run's key.
fn watch_call(op: &str, arg: &Value) -> String {
    format!("({WATCH_PAGE})({}, {}, {arg})", json!(watch_key()), json!(op))
}

/// What `watch` noted for a batch.
#[derive(Default)]
struct Watched {
    /// The scan's box of each id it watches.
    boxes: Map<String, Value>,
    /// Where an id's element was also noted, inside a frame of another site (one entry
    /// a level), in extension mode: the frame's id.
    frames: HashMap<String, Vec<i64>>,
    /// The same over CDP: the session, and the world of its own, the look runs in.
    worlds: HashMap<String, Vec<(String, Option<i64>)>>,
    /// The sessions `watch` opened (frames in another process), let go when the batch ends.
    opened: Vec<String>,
}

/// One run of WATCH_PAGE over CDP, in a session (in a world of its own when `world`).
fn page_run(cdp: &mut Cdp, sess: &str, world: Option<i64>, op: &str, arg: &Value) -> Option<Value> {
    let mut params = json!({"expression": watch_call(op, arg), "returnByValue": true});
    if let Some(id) = world {
        params["contextId"] = json!(id);
    }
    let r = cdp.rpc("Runtime.evaluate", params, Some(sess), 1.0).ok()?;
    r.get("result")?.get("value").cloned()
}

/// Over CDP, the way into the frame of another site that WATCH_PAGE's frame list holds
/// at `n`: (session, world). A frame in another process is a target with a session of
/// its own; one in the same process gets a world of its own in it.
fn frame_way(
    cdp: &mut Cdp,
    sess: &str,
    world: Option<i64>,
    n: i64,
    opened: &mut Vec<String>,
) -> Option<(String, Option<i64>)> {
    let list = json!(format!("{}f", watch_key()));
    let mut params = json!({"expression": format!("window[{list}][{n}]")});
    if let Some(id) = world {
        params["contextId"] = json!(id);
    }
    let r = cdp.rpc("Runtime.evaluate", params, Some(sess), 1.0).ok()?;
    let object = r.get("result")?.get("objectId")?.as_str()?.to_string();
    let node = cdp.rpc("DOM.describeNode", json!({"objectId": object}), Some(sess), 1.0).ok();
    let _ = cdp.send("Runtime.releaseObject", json!({"objectId": object}), Some(sess));
    let frame = node?.get("node")?.get("frameId")?.as_str()?.to_string();
    if let Ok(a) = cdp.rpc("Target.attachToTarget", json!({"targetId": frame, "flatten": true}), None, 1.0) {
        let s = a.get("sessionId")?.as_str()?.to_string();
        opened.push(s.clone());
        return Some((s, None));
    }
    let made = cdp
        .rpc("Page.createIsolatedWorld", json!({"frameId": frame, "worldName": watch_key()}), Some(sess), 1.0)
        .ok()?;
    Some((sess.to_string(), Some(made.get("executionContextId")?.as_i64()?)))
}

/// watch() over CDP: the page's top frame, then each frame of another site a point falls
/// in, one level at a time. The ids noted in the top frame, or None when it could not say.
fn watch_over_cdp(cdp: &mut Cdp, top: &str, points: &Value, w: &mut Watched) -> Option<Vec<String>> {
    let first = page_run(cdp, top, None, "watch", points)?;
    let found: Vec<String> =
        first.get("found")?.as_array()?.iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
    // The frames to go into: the way into the level above, and what it handed back.
    let mut jobs = vec![((top.to_string(), None), first.get("deeper").cloned().unwrap_or(Value::Null))];
    for _ in 0..4 {
        let mut next = Vec::new();
        for ((sess, world), deeper) in jobs {
            // One frame, one run: the points of one place go in together.
            let mut places: Vec<(String, Vec<Value>, i64)> = Vec::new();
            for d in deeper.as_array().into_iter().flatten() {
                let (Some(place), Some(pts), Some(n)) =
                    (d.get(0).and_then(Value::as_str), d.get(1).and_then(Value::as_array), d.get(2).and_then(Value::as_i64))
                else {
                    continue;
                };
                match places.iter_mut().find(|p| p.0 == place) {
                    Some(p) => p.1.extend(pts.iter().cloned()),
                    None => places.push((place.to_string(), pts.clone(), n)),
                }
            }
            for (_, pts, n) in places {
                let Some(way) = frame_way(cdp, &sess, world, n, &mut w.opened) else {
                    continue;
                };
                let Some(v) = page_run(cdp, &way.0, way.1, "watch", &Value::Array(pts)) else {
                    continue;
                };
                for id in v.get("found").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
                    w.worlds.entry(id.to_string()).or_default().push(way.clone());
                }
                next.push((way, v.get("deeper").cloned().unwrap_or(Value::Null)));
            }
        }
        if next.is_empty() {
            break;
        }
        jobs = next;
    }
    Some(found)
}

/// The id a page action acts on, when `watch` noted it.
fn watched_id(action: &Value, w: &Watched) -> Option<String> {
    let kind = action.get("type").map(py_str_of).unwrap_or_default();
    let id = action.get("id").and_then(|v| super::service::py_int_value(v).ok())?.to_string();
    (ON_THE_PAGE.contains(&kind.trim()) && w.boxes.contains_key(&id)).then_some(id)
}

/// The watchdog's look at `next`'s element, for the settle before it to carry: (for
/// Chrome's CDP, for the extension). None when nothing is watched there.
fn look_for(next: &Value, w: &Watched) -> Option<(String, Value)> {
    let id = watched_id(next, w)?;
    let ids = json!([id]);
    let frames = w.frames.get(&id).cloned().unwrap_or_default();
    Some((watch_call("follow", &ids), json!({"key": watch_key(), "ids": ids, "frames": frames})))
}

/// Routes one step's actions against the live browser.
pub struct ControllerView {
    /// The scanner owns the CDP connection, so every page action has to go
    /// through it — there is no second channel to the browser.
    scanner: Arc<Mutex<ScannerInner>>,
    stop_event: Option<Py<PyAny>>,
    /// Parallel-run mode: this agent drives exactly ONE dedicated tab, so the
    /// tab-lifecycle tools (new_tab/switch_tab/close_tab) are refused here as
    /// a backstop for providers that don't enforce the tool registry.
    single_tab: bool,
    /// The app's way to ask the user (user_choice, ask_user): called with
    /// (tool, question, options), it holds until they answer and returns
    /// (row picked, text), or None once the run is stopped. None here: nobody
    /// can answer (a terminal run, a sub-agent), and the tools are not offered.
    ask: Option<Py<PyAny>>,
    /// The app's tool line: hears each call as it starts (`starts`).
    tool_callback: Option<Py<PyAny>>,
    pub controller_service: ControllerService,
    pub todo_tracker: todo_tracker::service::TodoTrackerService,
    pub scratchpad_service: scratchpad::service::ScratchpadService,
    /// The ids from the scan the model was just shown — replaced per step by
    /// set_elements.
    state: Mutex<ElementsState>,
}

struct ElementsState {
    elements: Map<String, Value>,
}

impl ControllerView {
    /// `browser_dir` is AutoCua/browser, where the scratchpad/todo files live.
    /// `session_id` scopes them to scratchpad/{sid}/ so parallel agents never
    /// share notes; `single_tab` marks a parallel agent pinned to one tab.
    pub fn new(
        browser_dir: &std::path::Path,
        session_id: Option<&str>,
        single_tab: bool,
        scanner: Arc<Mutex<ScannerInner>>,
        stop_event: Option<Py<PyAny>>,
        ask: Option<Py<PyAny>>,
        tool_callback: Option<Py<PyAny>>,
    ) -> std::io::Result<Self> {
        let scratchpad_base = match session_id {
            Some(sid) => browser_dir.join("scratchpad").join(sid),
            None => browser_dir.join("scratchpad"),
        };
        Ok(ControllerView {
            scanner,
            stop_event,
            single_tab,
            ask,
            tool_callback,
            controller_service: ControllerService,
            todo_tracker: todo_tracker::service::TodoTrackerService::new(&scratchpad_base)?,
            scratchpad_service: scratchpad::service::ScratchpadService::new(&scratchpad_base)?,
            state: Mutex::new(ElementsState { elements: Map::new() }),
        })
    }

    // ------------------------------------------------------------------ setup

    /// Hand over the ids from the scan the model was just shown. The app-name
    /// parameter is accepted for signature parity with the mac/ios controllers
    /// and unused here: nothing in the browser agent ever read it.
    pub fn set_elements(&self, elements_mapping: Map<String, Value>, _application_name: &str) {
        self.state.lock().unwrap().elements = elements_mapping;
    }

    // ---------------------------------------------------------------- helpers

    fn stopped(&self, py: Python<'_>) -> PyResult<bool> {
        match &self.stop_event {
            Some(ev) => ev.bind(py).call_method0("is_set")?.is_truthy(),
            None => Ok(false),
        }
    }

    /// Call number `index` (from 0) of this step starts now: the tool line shows it.
    fn starts(&self, py: Python<'_>, index: usize) {
        if let Some(cb) = &self.tool_callback {
            crate::call_starts(cb.bind(py), index);
        }
    }

    /// After a page action that succeeded, wait until the page has taken it:
    /// the page's own pace, not the clock's (see settle_after_action).
    ///
    /// After EVERY page action — the last one of a batch and a lone one
    /// included, not only between the actions of a batch, which is how this
    /// started. The scan that follows a step reads the page the moment the
    /// step returns, and the scanner's own settle counts network requests
    /// only. A dialog that closes with nothing in flight — Google Flights'
    /// date picker keeps its full layout for ~300ms after Done while the
    /// button's ripple plays, then goes display:none — was still in the DOM
    /// snapshot and already gone from the screenshot taken a moment later.
    /// The model was handed the tree of a page that no longer existed, and
    /// clicked "Done. Search for one-way flights…" on a spot that was the
    /// map by then. An idle page answers in about a tenth of a second; the
    /// scan itself is untouched.
    ///
    /// `look`: the watchdog's look at the next action's element, which rides on the
    /// same call to the page (see `follow`); what it found comes back.
    fn settle_after(&self, py: Python<'_>, result: &Value, look: Option<(String, Value)>) -> Option<Value> {
        let ok = result.get("status").and_then(Value::as_str) == Some("success");
        let tool = result.get("tool").and_then(Value::as_str).unwrap_or("");
        if !ok
            || !(ON_THE_PAGE.contains(&tool) || matches!(tool, "run_script" | "dialog"))
        {
            return None;
        }
        // Nothing reads the page after a Stop, so waiting on it only delays
        // the stop — by up to the cap on a page that never goes quiet.
        if self.stopped(py).unwrap_or(false) {
            return None;
        }
        super::service::settle_after_action_then(py, &self.scanner, look).1
    }

    // ----------------------------------------------------------------- routing

    /// Execute this step's actions in order. Never returns a tool failure as
    /// an error — a failed action becomes a failed RESULT so the model sees
    /// it and can recover. (A raised Python error — KeyboardInterrupt — still
    /// flies, exactly as it did through Python's `except Exception`.)
    pub fn route_action(&self, py: Python<'_>, actions: &Value) -> PyResult<Value> {
        let actions: Vec<Value> = match actions {
            Value::Object(_) => vec![actions.clone()],
            Value::Array(items) => items.clone(),
            _ => Vec::new(),
        };

        if actions.len() == 1 {
            self.starts(py, 0);
            let (result, opened) = self.one(py, &actions[0])?;
            // A page frozen by the popup this action opened has nothing to settle.
            if !opened {
                self.settle_after(py, &result, None);
            }
            return Ok(result);
        }

        // The watchdog (`watch`, `follow`): each later action of the batch acts on its
        // element where that element is when its turn comes.
        let watched = self.watch(py, &actions);
        // What the last settle's look found for the next action's element.
        let mut rode: Option<Value> = None;
        let mut results: Vec<Value> = Vec::new();
        let mut failed_at: Option<usize> = None;
        // The action that opened a popup: the page is frozen behind it, so the rest
        // of the batch waits for the model's answer.
        let mut popup_at: Option<usize> = None;
        for (n, action) in actions.iter().enumerate() {
            let n = n + 1;
            if self.stopped(py)? {
                results.push(json!({
                    "status": "stopped",
                    "tool": action.get("type").cloned().unwrap_or(Value::Null),
                    "message": "stopped by user",
                }));
                continue;
            }
            if let Some(failed) = failed_at {
                // Everything after a failure is reported, never silently
                // dropped: the loop pairs results to tool calls one-for-one
                // and a short list breaks the transcript. Saying WHICH action
                // broke the chain also tells the model why its later steps
                // did not happen.
                let failed_tool = results[failed - 1].get("tool").cloned().unwrap_or(Value::Null);
                results.push(json!({
                    "status": "not_run",
                    "tool": action.get("type").cloned().unwrap_or(Value::Null),
                    "message": format!(
                        "not run - stopped by the failure of action {failed} \
                         ({}). The page may have \
                         changed, so re-read the latest element_tree before retrying.",
                        py_str_of(&failed_tool)
                    ),
                }));
                continue;
            }
            if let Some(at) = popup_at {
                results.push(json!({
                    "status": "not_run",
                    "tool": action.get("type").cloned().unwrap_or(Value::Null),
                    "message": format!(
                        "not run - action {at} opened a popup that freezes the page until it \
                         is answered: answer it first (see <dialog> in the next input)"
                    ),
                }));
                continue;
            }
            self.starts(py, n - 1);
            if n > 1 {
                self.follow(py, action, &watched, rode.take());
            }
            let (result, opened) = self.one(py, action)?;
            let ok_so_far = result.get("status").and_then(Value::as_str) == Some("success");
            let tool = result.get("tool").and_then(Value::as_str).unwrap_or("").to_string();
            if ok_so_far && tool == "wait" {
                // A `wait` inside the batch sleeps here, where it was asked
                // for. One that ENDS the batch is slept by the agent loop
                // instead, which keeps checking the stop event as it goes.
                if n < actions.len() {
                    let secs = result.get("duration").and_then(Value::as_f64).unwrap_or(0.0).max(0.0);
                    let mut left = secs;
                    while left > 0.0 {
                        if self.stopped(py)? {
                            break;
                        }
                        let chunk = left.min(0.25);
                        py.detach(|| std::thread::sleep(std::time::Duration::from_secs_f64(chunk)));
                        left -= chunk;
                    }
                }
            } else if !opened {
                // Every page action is followed by a settle, the LAST one of
                // the batch included: whatever comes next — the next action,
                // or the scan — assumes the page has taken this one. The
                // watchdog's look at the next action's element rides on it.
                let look = actions.get(n).and_then(|next| look_for(next, &watched));
                rode = self.settle_after(py, &result, look);
            }
            // A batch is a chain: each action assumes the page the previous
            // one left behind. Running on past a failure acts on a page that
            // never arrived, with ids resolved against a scan that is now
            // wrong.
            let ok = result.get("status").and_then(Value::as_str) == Some("success");
            results.push(result);
            if !ok {
                failed_at = Some(n);
            }
            if opened {
                popup_at = Some(n);
            }
        }

        // The sessions the watchdog opened into frames of other sites, let go.
        if !watched.opened.is_empty() {
            let opened = watched.opened.clone();
            super::service::scan_op(py, &self.scanner, move |s| {
                s.with_tab(|cdp, _| {
                    for sess in &opened {
                        let _ = cdp.send("Target.detachFromTarget", json!({"sessionId": sess}), None);
                    }
                    Ok(())
                })
            })
            .ok();
        }

        // "stopped" has to surface on the envelope too — the loop checks the
        // top-level status to decide whether the run was interrupted.
        let status = if results
            .iter()
            .any(|r| r.get("status").and_then(Value::as_str) == Some("stopped"))
        {
            "stopped"
        } else if failed_at.is_some() {
            "error"
        } else {
            "success"
        };
        Ok(json!({"status": status, "action": "multiple", "results": results}))
    }

    // --------------------------------------------------------------- watchdog

    /// The watchdog, before a batch's first action, while the page is still the one
    /// the scan saw: notes, in the page, the element at each later action's target
    /// (what a press there hits), inside frames too. An earlier action of the batch can
    /// move the elements the later ones act on (a field that grows, an error line that
    /// comes in above a button); `follow` then finds that same element again. One quick
    /// read of the page, no wait (one more a level for a frame of another site).
    fn watch(&self, py: Python<'_>, actions: &[Value]) -> Watched {
        let elements = self.state.lock().unwrap().elements.clone();
        let mut w = Watched::default();
        let mut points = Vec::new();
        for action in actions.iter().skip(1) {
            let kind = action.get("type").map(py_str_of).unwrap_or_default();
            let Some(id) = action.get("id").and_then(|v| super::service::py_int_value(v).ok()) else {
                continue;
            };
            let Some(rect) = elements.get(&id.to_string()).and_then(|e| e.get("rect")) else {
                continue;
            };
            let r: Vec<f64> = rect.as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
            if ON_THE_PAGE.contains(&kind.trim()) && r.len() == 4 {
                points.push(json!([id.to_string(), r[0] + r[2] / 2.0, r[1] + r[3] / 2.0]));
                w.boxes.insert(id.to_string(), rect.clone());
            }
        }
        if w.boxes.is_empty() {
            return w;
        }
        let points = Value::Array(points);
        let noted = super::service::scan_op(py, &self.scanner, |s| {
            let mut deep = Watched::default();
            if s.bridged() {
                let r = s.bridge_call(json!({"type": "watch", "key": watch_key(), "points": points}))?;
                let v = r.get("watch").cloned().unwrap_or(Value::Null);
                for (id, list) in v.get("frames").and_then(Value::as_object).into_iter().flatten() {
                    deep.frames.insert(id.clone(), list.as_array().into_iter().flatten().filter_map(Value::as_i64).collect());
                }
                let found = v
                    .get("found")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect::<Vec<_>>());
                return Ok((found, deep));
            }
            let found = s.with_tab(|cdp, sess| Ok(watch_over_cdp(cdp, sess, &points, &mut deep)))?;
            Ok((found, deep))
        });
        match noted {
            Ok((Some(found), deep)) => {
                w.boxes.retain(|id, _| found.contains(id));
                Watched { boxes: w.boxes, ..deep }
            }
            _ => Watched::default(),
        }
    }

    /// The watchdog, right before a later action of the batch: where the element
    /// `watch` noted for its target is now (`rode`: what the last action's settle
    /// already found, the same look on the same call; else it looks now). Moved: the
    /// target's box in the ids the action is handed moves by as far (the scan's box
    /// plus the move), so the press lands on that same element. Not moved, or nothing
    /// it can tell (gone from the page, another page now): the scan's box.
    fn follow(&self, py: Python<'_>, action: &Value, w: &Watched, rode: Option<Value>) {
        let Some(id) = watched_id(action, w) else {
            return;
        };
        let scan: Vec<f64> = w.boxes[&id].as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
        let ids = json!([id]);
        let frames = w.frames.get(&id).cloned().unwrap_or_default();
        let worlds = w.worlds.get(&id).cloned().unwrap_or_default();
        // Each frame of another site it is in has its own share of the move.
        let levels = frames.len() + worlds.len();
        let answer = super::service::scan_op(py, &self.scanner, |s| {
            if s.bridged() {
                let r = match rode {
                    Some(r) => r,
                    None => s.bridge_call(json!({"type": "follow", "key": watch_key(), "ids": ids, "frames": frames}))?,
                };
                let inner = r.get("inner").and_then(Value::as_array).cloned().unwrap_or_default();
                return Ok((r.get("top").cloned().unwrap_or(Value::Null), inner));
            }
            Ok(s.with_tab(|cdp, sess| {
                let top = match rode {
                    Some(v) => v,
                    None => page_run(cdp, sess, None, "follow", &ids).unwrap_or(Value::Null),
                };
                let inner = worlds.iter().map(|(ws, wc)| page_run(cdp, ws, *wc, "follow", &ids).unwrap_or(Value::Null));
                Ok((top, inner.collect::<Vec<_>>()))
            })?)
        });
        let part = |v: &Value| -> Option<(f64, f64)> {
            let a = v.get(&id)?.as_array()?;
            Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?))
        };
        let moved = answer
            .ok()
            .and_then(|(top, inner)| {
                let (mut dx, mut dy) = part(&top)?;
                let mut seen = 0;
                for v in inner.iter().filter(|v| v.get(&id).is_some()) {
                    let (x, y) = part(v)?;
                    dx += x;
                    dy += y;
                    seen += 1;
                }
                (seen == levels).then_some((dx, dy))
            })
            .filter(|(dx, dy)| dx.abs() > MOVED_PX || dy.abs() > MOVED_PX)
            .unwrap_or((0.0, 0.0));
        if let Some(e) = self.state.lock().unwrap().elements.get_mut(&id).and_then(Value::as_object_mut) {
            e.insert("rect".into(), json!([scan[0] + moved.0, scan[1] + moved.1, scan[2], scan[3]]));
        }
    }

    /// Run the tool, then tell the truth about what else happened.
    ///
    /// A dialog that blocked the page, a renderer that died — these arrive on
    /// the socket while a tool is running and used to go nowhere. The tool
    /// then answered "clicked [3]" and the model had no way to know why the
    /// page it saw next made no sense. Appending them here covers every tool
    /// at once, including the early-return branches inside `one_inner`.
    ///
    /// Also returns whether the action opened a popup (a JavaScript alert, confirm
    /// or prompt): the page is frozen behind it until the model answers it, which
    /// the next input shows as `<dialog>`.
    fn one(&self, py: Python<'_>, action: &Value) -> PyResult<(Value, bool)> {
        // What the page did before this action — while the model was
        // thinking, or during an earlier action of the batch, a page load
        // included — is not this action's doing, and must not hold the scan.
        super::service::scan_op(py, &self.scanner, |s| {
            s.begin_action();
            Ok(())
        })
        .ok();
        let kind = action.get("type").map(py_str_of).unwrap_or_default().trim().to_string();
        // A popup holding the current tab freezes its page: an action on it would wait
        // for nothing, so it is refused, and the model answers the popup first.
        let held = super::service::scan_op(py, &self.scanner, |s| Ok(s.open_dialog()))
            .ok()
            .flatten();
        if held.is_some() && HELD_BY_POPUP.contains(&kind.as_str()) {
            let refused = json!({"status": "error", "tool": kind, "message": crate::browser::connector::DIALOG_OPEN});
            return Ok((refused, false));
        }
        // A tab that got onto the Chrome Web Store anyway (a redirect, a script) takes
        // no page action and runs no script, in either mode (the owner's rule): it can
        // only be left. Where the tab is now is asked of the browser (one cheap call):
        // the last scan can be a step behind a page that moved since.
        let store = super::service::scan_op(py, &self.scanner, |s| {
            let tab = if ON_THE_PAGE.contains(&kind.as_str()) {
                s.current_target_id().ok()
            } else if kind == "run_script" {
                // The tab run_script will run in: its [n] read as the tool reads it.
                action
                    .get("id")
                    .and_then(|id| super::service::py_int_value(id).ok())
                    .and_then(|n| s.listed_tab(n))
            } else {
                None
            };
            Ok(tab.is_some_and(|id| web_store_url(&s.tab_url_now(&id))))
        })
        .unwrap_or(false);
        if store {
            let message = format!("{WEB_STORE_BLOCKED}. Leave it with navigate_tab back, update_tab or new_tab");
            return Ok((json!({"status": "error", "tool": kind, "message": message}), false));
        }
        let mut result = self.one_inner(py, action)?;
        // Where the tabs are now, in case the browser goes away before the
        // next scan (ScannerInner::revive reopens them).
        super::service::scan_op(py, &self.scanner, |s| {
            s.note_tabs();
            Ok(())
        })
        .ok();
        let notes: Vec<String> =
            super::service::scan_op(py, &self.scanner, |s| Ok(s.take_notices()))
                .unwrap_or_default();
        if !notes.is_empty() {
            let base = result
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let joined = notes.join(" ");
            let message = if base.is_empty() {
                joined
            } else {
                format!("{base} Note: {joined}")
            };
            if let Some(obj) = result.as_object_mut() {
                obj.insert("message".into(), Value::String(message));
            }
        }
        // A popup this action opened (a click on "Delete", an Enter on a form), one it
        // moved onto (switch_tab to a held tab), or the next one a page opened the
        // moment `dialog` answered the last: the action is done, and the page waits
        // for the model's answer. A tool cut short by it reads the same.
        let mut opened = false;
        // `dialog` looks only after an answer that went through: one that failed
        // (no such button) leaves the same popup open, which is no news.
        let answered = result.get("status").and_then(Value::as_str) == Some("success");
        let look = if kind == "dialog" { answered } else { held.is_none() };
        if look {
            let popup = super::service::scan_op(py, &self.scanner, |s| Ok(s.open_dialog()))
                .ok()
                .flatten();
            if let Some(popup) = popup {
                opened = true;
                let field = |k: &str| popup.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
                let note = format!(
                    "A JavaScript {} saying \"{}\" is now open on the page, which is frozen \
                     until it is answered: the next input shows it as <dialog>, to answer with \
                     `dialog`.",
                    field("type"),
                    field("message")
                );
                let ok = result.get("status").and_then(Value::as_str) == Some("success");
                let base = result.get("message").and_then(Value::as_str).unwrap_or("").trim().to_string();
                let message = if ok && !base.is_empty() {
                    format!("{base}. {note}")
                } else {
                    format!("{kind} was cut short by a popup. {note}")
                };
                if let Some(obj) = result.as_object_mut() {
                    obj.insert("status".into(), json!("success"));
                    obj.insert("message".into(), Value::String(message));
                }
            }
        }
        // A value the vault typed can come back in any result (a script that
        // reads the form, a label that holds it): it reads as [vault]. Not in
        // `done`: that is the model's own answer to the user, not the page's.
        if kind != "done" {
            vault::service::hide_json(&mut result);
        }
        Ok((result, opened))
    }

    fn one_inner(&self, py: Python<'_>, action: &Value) -> PyResult<Value> {
        let kind = action
            .get("type")
            .filter(|v| truthy(v))
            .map(|v| py_str_of(v).trim().to_string())
            .unwrap_or_default();
        let elements = self.state.lock().unwrap().elements.clone();
        let get = |key: &str| action.get(key).cloned().unwrap_or(Value::Null);
        let sc = &self.scanner;

        // Single-tab agents have no tab lifecycle. The tools are already
        // absent from their registry; this arm catches non-strict providers
        // that emit the name anyway.
        if self.single_tab && matches!(kind.as_str(), "new_tab" | "switch_tab" | "close_tab") {
            return Ok(json!({
                "status": "error", "tool": kind,
                "message": "this session drives a single dedicated tab - there are no \
                            tab tools here. Navigate the current tab with `update_tab` \
                            (url) or `navigate_tab` (back/forward/reload) instead.",
            }));
        }

        let outcome = match kind.as_str() {
            // ------------------------------------------------- page actions
            "new_tab" => tab::service::open_new(py, sc, &get("value")),
            "switch_tab" => tab::service::switch(py, sc, &get("id")),
            "close_tab" => tab::service::close(py, sc, &get("id")),
            "update_tab" => tab::service::update(py, sc, &get("value")),
            "navigate_tab" => tab::service::navigate(py, sc, &get("value")),
            "click" => click::service::click(py, sc, &get("id"), &get("times"), &elements),
            "hold_click" => {
                click::service::hold_click(py, sc, &get("id"), &get("time"), &elements)
            }
            // The two that take a point of the screenshot instead of an [id].
            "ground_click" => {
                ground::service::ground_click(py, sc, &get("x"), &get("y"), &get("text"), &elements)
            }
            "ground_drag" => ground::service::ground_drag(
                py, sc, [&get("from_x"), &get("from_y")], [&get("to_x"), &get("to_y")], &elements,
            ),
            "input" => input::service::type_into(
                py, sc, &get("id"), &get("value"), &get("enter"), &elements,
            ),
            "vault" => vault::service::fill(py, sc, &get("id"), &get("value"), &elements),
            "keyboard" => keyboard::service::shortcut(py, sc, &get("value")),
            "dialog" => dialog::service::answer(py, sc, &get("id"), &get("value")),
            // run_script: each `type` goes to its own door in the run_script
            // folder. It arrives as `script_type`: the action's own `type` is
            // the tool's name (tool_calls_to_steps).
            "run_script" => match py_str_of_or_empty(&get("script_type")).trim().to_lowercase().as_str() {
                "action" => run_script::service::action(py, sc, &get("id"), &get("value")),
                "scrape" => run_script::service::scrape(py, sc, &get("id"), &get("value")),
                _ => Err(ActErr::Msg(
                    "run_script's `type` is \"action\" (do something in the page) or \"scrape\" (read data out of it)"
                        .to_string(),
                )),
            },
            // Scrape mode, which a run_script scrape opened: the next three
            // screens with the same script, the index that keeps a chunk, and
            // the way out. `index_read` brings a stored index back, on the
            // page steps.
            // A skill's text into the history, or out of it. Its `type` travels
            // as `script_type` like run_script's (tool_calls_to_steps).
            "skills" => skills::service::run(&get("script_type"), &get("id")),
            "more" => run_script::service::more(py, sc),
            "index" => run_script::service::index(py, sc, &get("title"), &get("pending"), &get("value")),
            "index_read" => run_script::service::index_read(&get("id")),
            "exit_scrape_mode" => run_script::service::exit_scrape_mode(&get("value")),
            "scroll" => scroll::service::scroll(py, sc, &get("id"), &get("direction"), &elements),
            "wait" => wait::service::wait(&get("value")),
            // -------------------------------------------------- bookkeeping
            "scratchpad" => {
                let value = py_str_of_or_empty(&get("value")).trim().to_string();
                if value.is_empty() {
                    Ok(json!({"status": "error", "tool": "scratchpad",
                              "message": "empty scratchpad entry"}))
                } else {
                    let ok = self.scratchpad_service.append_scratchpad(&value);
                    Ok(json!({
                        "status": if ok { "success" } else { "error" },
                        "tool": "scratchpad",
                        "message": if ok { "recorded" } else { "could not write the scratchpad" },
                    }))
                }
            }
            "todo_list" => {
                let value = py_str_of_or_empty(&get("value")).trim().to_string();
                let ok = self.todo_tracker.save_todo(&value);
                Ok(json!({
                    "status": if ok { "success" } else { "error" },
                    "action": if ok { json!("todo_created") } else { Value::Null },
                    "tool": "todo_list",
                    "message": if ok { "todo list saved" } else { "could not write the todo list" },
                }))
            }
            "update_todo" => {
                let raw = py_str_of_or_empty(&get("value")).trim().to_string();
                // The first number in it: "2 (128GB)" is task 2, not 2128.
                let digits: String = raw
                    .chars()
                    .skip_while(|c| !c.is_ascii_digit())
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                if digits.is_empty() {
                    Ok(json!({"status": "error", "tool": "update_todo",
                              "message": format!("'{raw}' has no task number in it")}))
                } else {
                    let num: i64 = digits.parse().unwrap_or(i64::MAX);
                    // A ToDo has to exist before a task can be marked. Saying
                    // WHICH thing is missing turns a dead end into a step the
                    // model can recover from.
                    if !self.todo_tracker.todo_file.exists() {
                        Ok(json!({"status": "error", "tool": "update_todo",
                                  "message": format!(
                                      "no todo list exists yet, so there is no task \
                                       #{num} to mark - call `todo_list` first, \
                                       then update it.")}))
                    } else {
                        let ok = self.todo_tracker.update_task(num);
                        Ok(json!({
                            "status": if ok { "success" } else { "error" },
                            "action": if ok { json!("todo_updated") } else { Value::Null },
                            "tool": "update_todo",
                            "message": if ok {
                                format!("task #{num} marked complete")
                            } else {
                                format!("could not mark task #{num} complete")
                            },
                        }))
                    }
                }
            }
            // One ToDo line replaced by its number (or removed, with an empty
            // value) when the site shows its proof cannot work as written. The
            // reason is required: it is kept beside the line.
            "rewrite_todo" => {
                let raw = py_str_of_or_empty(&get("line")).trim().to_string();
                let value = py_str_of_or_empty(&get("value"));
                // A few words: the reason sits on the line, shown every step. Its
                // round brackets become square ones, so the "(why: ...)" around
                // it always closes and a later rewrite can take it off cleanly.
                let mut reason = py_str_of_or_empty(&get("reason"))
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .replace('(', "[")
                    .replace(')', "]");
                if reason.chars().count() > 160 {
                    reason = reason.chars().take(157).collect::<String>() + "...";
                }
                // The first number in it: "#2. - [ ] 128GB: ..." is line 2, not 2128.
                let digits: String = raw
                    .chars()
                    .skip_while(|c| !c.is_ascii_digit())
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                if digits.is_empty() {
                    Ok(json!({"status": "error", "tool": "rewrite_todo",
                              "message": format!("'{raw}' has no task number in it")}))
                } else if reason.is_empty() {
                    Ok(json!({"status": "error", "tool": "rewrite_todo",
                              "message": "no reason given - say in `reason` what the page showed \
                                          that the line does not say"}))
                } else {
                    let num: i64 = digits.parse().unwrap_or(i64::MAX);
                    Ok(match self.todo_tracker.rewrite_task(num, &value, &reason) {
                        Ok(todo_tracker::service::Rewritten::Reworded) => json!({
                            "status": "success", "action": "todo_rewritten", "tool": "rewrite_todo",
                            "message": format!("task #{num} replaced and open again"),
                        }),
                        Ok(todo_tracker::service::Rewritten::Removed) => json!({
                            "status": "success", "action": "todo_rewritten", "tool": "rewrite_todo",
                            "message": format!("task #{num} removed; the other lines keep their numbers \
                                                until the list is written again"),
                        }),
                        Err(message) => json!({"status": "error", "tool": "rewrite_todo", "message": message}),
                    })
                }
            }
            // ------------------------------------------------------ the user
            "user_choice" | "ask_user" => self.ask_user(py, &kind, action),
            // --------------------------------------------------- completion
            "done" => {
                // The agent is letting go of the browser, so the pointer that
                // says it is holding it comes off the page. Best-effort and
                // ignored on failure: the run has ENDED, and a cursor that
                // will not fade is no reason to fail the summary that tells
                // the user what happened.
                super::service::scan_op(py, sc, |s| {
                    s.cursor_hide();
                    Ok(())
                })
                .ok();
                done::service::finish(&get("value"))
            }
            _ => Ok(json!({"status": "error", "tool": kind,
                           "message": format!("no handler for action '{kind}'")})),
        };

        match outcome {
            Ok(v) => Ok(v),
            Err(ActErr::Msg(message)) => Ok(json!({
                "status": "error", "tool": kind, "message": message,
            })),
            Err(ActErr::Py(e)) => Err(e),
        }
    }

    /// user_choice and ask_user: the question goes to the user in the app
    /// (the strip above the chat box, ui/chat_input/user_choice) and the run
    /// holds there, with no time limit, until they answer. Their answer comes
    /// back as one line. Stop ends the wait.
    fn ask_user(&self, py: Python<'_>, kind: &str, action: &Value) -> Result<Value, ActErr> {
        // Never offered where nobody can answer (tool_registry USER_TOOLS);
        // a model that calls one anyway is told so, not left waiting.
        let Some(ask) = &self.ask else {
            return Err(ActErr::Msg(format!(
                "`{kind}` is not available in this run: nobody is here to answer"
            )));
        };
        let field = |k: &str| py_str_of_or_empty(action.get(k).unwrap_or(&Value::Null)).trim().to_string();
        let question = field("value");
        if question.is_empty() {
            return Err(ActErr::Msg("empty question: write it in `value`".to_string()));
        }
        // The options in the order the user sees them; an empty one is left out.
        let options: Vec<String> = if kind == "user_choice" {
            ["option_1", "option_2", "option_3"].iter().map(|k| field(k)).filter(|o| !o.is_empty()).collect()
        } else {
            Vec::new()
        };
        if kind == "user_choice" && options.is_empty() {
            return Err(ActErr::Msg("no option: `option_1` is the one you recommend most".to_string()));
        }
        let answer = ask.bind(py).call1((kind, &question, options.clone())).map_err(ActErr::Py)?;
        if answer.is_none() {
            return Ok(json!({"status": "stopped", "tool": kind, "message": "stopped by user"}));
        }
        // "paused": the user left the question waiting (New chat, another chat,
        // the app closing; ui/service.py ask_in_page). The run ends here, saved
        // as waiting with it, and their answer comes as the chat's next request.
        if answer.is_instance_of::<pyo3::types::PyString>() {
            return Ok(json!({"status": "stopped", "tool": kind, "message":
                "the user has not answered yet: the run paused here, and their answer comes as the next request"}));
        }
        // While they answered, tabs may have closed: this agent's own open again in
        // the same place, so the next input lists them as before (browser.rs keep_tabs).
        let _ = super::service::scan_op(py, &self.scanner, |s| s.keep_tabs());
        // The row they picked (1 to 3: an option; the one after: their own words).
        let (pick, text): (i64, String) = answer.extract().map_err(ActErr::Py)?;
        let picked = usize::try_from(pick).ok().and_then(|n| n.checked_sub(1)).and_then(|i| options.get(i));
        let line = match picked {
            Some(option) => format!("User selected: \"{option}\". Keep this answer in mind."),
            None if kind == "ask_user" => format!("User replied: \"{}\". Keep this answer in mind.", text.trim()),
            None => format!("User wrote their own answer: \"{}\". Keep this answer in mind.", text.trim()),
        };
        Ok(json!({"status": "success", "tool": kind, "message": line}))
    }
}

/// Python `str(x or "")`.
fn py_str_of_or_empty(v: &Value) -> String {
    if truthy(v) {
        py_str_of(v)
    } else {
        String::new()
    }
}

// ---------------------------------------------------------------------------
// Test hook — routes actions through a fresh ControllerView wired to an
// existing scanner, using that scanner's current element mapping. Exists so
// the controller can be exercised (and differentially tested) from Python
// without the whole agent loop.
// ---------------------------------------------------------------------------

#[pyfunction]
#[pyo3(signature = (scanner, actions, application_name=None))]
pub fn _route_action_debug<'py>(
    py: Python<'py>,
    scanner: Py<BrowserScanner>,
    actions: Bound<'py, PyAny>,
    application_name: Option<String>,
) -> PyResult<Bound<'py, PyAny>> {
    let browser_dir = crate::browser::browser_dir(py)?.clone();
    let inner = scanner.get().inner.clone();
    let view = ControllerView::new(&browser_dir, None, false, inner.clone(), None, None, None)
        .map_err(|e| pyo3::exceptions::PyIOError::new_err(e.to_string()))?;
    let mapping = {
        let guard = inner
            .lock()
            .map_err(|_| pyo3::exceptions::PyRuntimeError::new_err("scanner state poisoned"))?;
        guard.mapping.clone()
    };
    view.set_elements(mapping, application_name.as_deref().unwrap_or(""));
    let actions_val: Value = pythonize::depythonize(&actions)?;
    let result = view.route_action(py, &actions_val)?;
    pythonize::pythonize(py, &result).map_err(Into::into)
}
