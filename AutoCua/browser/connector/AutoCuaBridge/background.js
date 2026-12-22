// AutoCuaBridge: the agent reaches the browser through this extension instead of a
// debugging port. The agent runs a localhost websocket server; whoever launches Chrome
// writes its port and a per-launch token into config.json in this folder, and the
// extension dials it. element.js does the scanning; tools.js does the tools (click,
// input, keyboard, scroll, run_script, the tab moves, the cursor and the glow), the way
// AutoCua/browser/controller does them over CDP.
//
// Requests from the agent: {id, type: "scan", tabId?, overlay?, marks?, screenshot?},
// {id, type: "tabs"} and the tool requests listed in tools.js, each naming its tab;
// replies {id, result} or {id, error}. Messages from the extension carry no id or a
// string id: {type: "notice", text} when the browser did something behind the agent's
// back (a dialog answered, a page crashed), {type: "dialog", tabId, params} when a popup
// opens or closes, {type: "reopened", from, to} when a frozen or crashed tab was opened
// again, {type: "keepalive"}, {id: "x<n>", type: "save", ...} from the panel's Scan,
// and from the side panel (below) {id: "x<n>", type: "chat", text, provider, model, speed,
// thinking, session_id}, {id: "x<n>", type: "models"}, {id: "x<n>", type: "key", provider,
// key | vertex | delete}, {id: "x<n>", type: "status", session_id, history, open, download, scrape} and
// {id: "x<n>", type: "stop", session_id}, answered the same way.
importScripts("element.js", "tools.js");

elementTrackRequests();

// The agents on the line, one websocket each, by port. config.json in this folder lists
// them ({"bridges": [{port, token}, ...]}: bridge.rs writes one entry per Bridge and takes
// it out when that bridge goes), and every half second the worker dials each listed port
// it has no line to, so an agent that starts while others are on (the parallel runner's
// children) is on the line within a second. The hand test writes one entry the old way
// ({port, token}), which reads as a list of one. The desktop app's own line is listed
// with `app: true` (bridge.rs idle_serve): on for as long as the app is open, runs or no
// runs, it takes the side panel's requests and drives no tab, so it is no agent here:
// left out of who is last (toolsLastLine), of a new run's reset and of letting go.
const lines = new Map(); // port -> {port, token, app, ws, pending, next, opened}
let lastToken = null;

/// The line of the agent that drives a tab (tools.js toolsOurs), or null for a tab nobody
/// drives or an agent that is gone.
function lineOf(tabId) {
  const line = typeof tabId === "number" ? toolsOurs.get(tabId) : null;
  return line && line.ws && line.ws.readyState === WebSocket.OPEN ? line : null;
}

/// Send to one line, or to every open line when the message has no owner (a notice about
/// the browser as a whole).
function send(line, message) {
  const text = JSON.stringify(message);
  for (const l of line ? [line] : lines.values()) {
    if (l.ws && l.ws.readyState === WebSocket.OPEN) l.ws.send(text);
  }
}

// What the browser did behind an agent's back, sent on the moment it happens to the agent
// whose tab it concerns; the agent side keeps them for the next tool result (browser.rs
// take_notices). A notice about no tab in particular goes to every agent.
toolsOnNotice = (text, tabId) => send(lineOf(tabId), { type: "notice", text });

// A popup (alert, confirm or prompt) that opened on a tab (params) or closed (null): the agent side
// shows it in place of the page (bridge.rs dialogs) without having to ask.
toolsOnDialog = (tabId, params) => send(lineOf(tabId), { type: "dialog", tabId, params });

// A tab of an agent's that froze or crashed was closed and its page opened again in a new
// tab (tools.js toolsReopen): that agent drives the new one from now on.
toolsOnReopened = (from, to) => send(lineOf(from), { type: "reopened", from, to });

// Whether `line` is the only agent open, the app's own line not counted (tools.js
// toolsLetGo: the last agent to go takes the glow and the debugger off everything; one
// among others, off its own tabs only).
toolsLastLine = (line) => [...lines.values()].every((l) => l === line || !l.opened || l.app);

async function connect() {
  let cfg = null;
  try {
    cfg = await (await fetch(chrome.runtime.getURL("config.json"))).json();
  } catch (e) {
    cfg = null; // no config yet: nobody to talk to
  }
  const listed = !cfg ? [] : Array.isArray(cfg.bridges) ? cfg.bridges : [cfg];
  for (const entry of listed) {
    if (typeof entry.port === "number" && !lines.has(entry.port)) dial(entry.port, String(entry.token || ""), entry.app === true);
  }
  setTimeout(connect, 500);
}

function dial(port, token, app) {
  const line = { port, token, app, ws: null, pending: new Map(), next: 0, opened: false };
  lines.set(port, line);
  // The app's line takes only a dial that says it is one (bridge.rs try_accept).
  const ws = new WebSocket(`ws://127.0.0.1:${port}/bridge?token=${encodeURIComponent(token)}${app ? "&line=app" : ""}`);
  line.ws = ws;
  ws.onopen = () => {
    line.opened = true;
    if (app) return; // the app's own line: no run
    // A new run (no other agent on the line, and a token this worker has not seen):
    // whatever the person stopped in the last one is theirs to start again (tools.js
    // toolsStoppedByPerson). An agent joining a run already on resets nothing.
    if (token !== lastToken && toolsLastLine(line)) toolsReset();
    lastToken = token;
  };
  ws.onmessage = (ev) => handle(JSON.parse(ev.data), line);
  ws.onclose = () => {
    lines.delete(port);
    for (const [, p] of line.pending) {
      clearTimeout(p.timer);
      p.reject(new Error("the bridge closed"));
    }
    line.pending.clear();
    // The agent is gone: its run ended, or it was stopped with Ctrl-C, killed or crashed
    // (the system closes its socket in every case). Let its tabs go, the way Chrome drops
    // what a debugging-port client set up when its socket closes; the last agent to go
    // lets the whole browser go. The person's Cancel holds until a new token. A port
    // still listed is dialled again on the next pass. The app's own line drove nothing.
    if (line.opened && !app) toolsLetGo(line, toolsLastLine(line)).catch(() => {});
  };
}

// The tab a request names, or the active tab of the window last in front.
async function targetTab(tabId) {
  if (typeof tabId === "number") return chrome.tabs.get(tabId);
  const [tab] = await chrome.tabs.query({ active: true, lastFocusedWindow: true });
  if (!tab) throw new Error("no active tab");
  return tab;
}

// Requests this extension makes to the agent side, answered with {id, result} or
// {id, error}; string ids keep them apart from the agent's own numbered requests.
// `toApp`: to the desktop app's own line only (the side panel's); otherwise to a run's
// line when one is on, else the app's. With no line open yet it waits up to `waitMs`
// for one: a worker that has just woken dials within half a second (connect).
async function bridgeRequest(payload, timeoutMs = 10000, waitMs = 0, toApp = false) {
  const open = () => {
    const on = [...lines.values()].filter((l) => l.opened && l.ws && l.ws.readyState === WebSocket.OPEN);
    return toApp ? on.find((l) => l.app) : on.find((l) => !l.app) || on[0];
  };
  const until = Date.now() + waitMs;
  let line = open();
  while (!line && Date.now() < until) {
    await new Promise((r) => setTimeout(r, 100));
    line = open();
  }
  if (!line) throw new Error(toApp ? "the AutoCua app is not open" : "the bridge is not connected: open the AutoCua app, or run test.command");
  return new Promise((resolve, reject) => {
    const id = `x${++line.next}`;
    const timer = setTimeout(() => {
      line.pending.delete(id);
      reject(new Error("no answer from the bridge"));
    }, timeoutMs);
    line.pending.set(id, { resolve, reject, timer });
    line.ws.send(JSON.stringify({ id, ...payload }));
  });
}

async function handle(msg, line) {
  if (typeof msg.id === "string" && line.pending.has(msg.id)) {
    const p = line.pending.get(msg.id);
    line.pending.delete(msg.id);
    clearTimeout(p.timer);
    if (msg.error) p.reject(new Error(msg.error));
    else p.resolve(msg.result);
    return;
  }
  // A scan answers before the agent side's 40 s run out (browser.rs), whatever it is
  // still waiting on: past TOOLS_SCAN_DEADLINE_MS with an error naming that part
  // (`stage.at`). From then on the scan starts no new read or picture (`stage.late`:
  // tools.js toolsScanLoaded, element.js elementScan), and its own answer, should it come
  // later, is dropped. What was already on its way goes on: a picture can still turn to
  // the debugger (element.js elementShot), and a scan that then fails as timed out still
  // has its page asked whether it answers, and opened again when it does not (below).
  const stage = { at: "the tab" };
  let watch = null;
  const deadline = msg.type !== "scan" ? null : setTimeout(() => {
    stage.late = true;
    if (watch) watch.stop();
    send(line, { id: msg.id, error: `${TOOLS_SCAN_LATE} (${TOOLS_SCAN_DEADLINE_MS / 1000} s), still waiting for ${stage.at}` });
  }, TOOLS_SCAN_DEADLINE_MS);
  let reply;
  try {
    let result;
    switch (msg.type) {
      case "scan": {
        const tab = await targetTab(msg.tabId);
        // A page no extension may read, shown or on its way (a redirect to the Web Store
        // still pending): its own scan, which says so.
        const away = [tab.url, tab.pendingUrl].find((u) => u && toolsUnreachable(u));
        if (away) {
          result = toolsChromePageScan({ ...tab, url: away });
          break;
        }
        // A popup holds the page (before the read, or opening during it):
        // nothing can be read until it is answered, so the answer is the popup.
        const held = () => ({ dialog: toolsDialogs.get(tab.id) });
        if (toolsDialogs.has(tab.id)) {
          result = held();
          break;
        }
        // A page that froze is closed and opened again, which ends the read here with an
        // error (tools.js toolsWatchScan: a question just ahead of the read, 5 s for the
        // picture once the read is back, and a backstop for a read that never comes back).
        watch = toolsWatchScan(tab.id);
        try {
          try {
            // Read once the page has loaded, and again when the tab moves on to a new
            // page during the read (tools.js toolsScanLoaded). A tab in the background
            // (the person is looking at another one) is read where it is and
            // photographed through the debugger, like element.rs does.
            const read = (now) => elementScan(now, { ...msg, fallback: toolsScanFallback, watch, stage });
            result = await toolsUnlessDialog(tab.id, toolsScanLoaded(tab.id, read, stage), held);
          } catch (e) {
            // When that picture cannot be taken, the tab is put on show for Chrome's own
            // capture; not after the person took the browser back, nor once the scan
            // was answered at its deadline.
            if (tab.active || toolsStoppedByPerson || stage.late ||
                !/^screenshot failed/.test(String((e && e.message) || e))) throw e;
            if (await toolsPersonElsewhere(tab)) {
              // The person works in a tab of their own there (tools.js
              // toolsPersonElsewhere): the tab stays behind, and the page is read without
              // a picture, as when neither capture gives one (element.js elementScan).
              stage.at = "the read of the page without a picture";
              result = await toolsScanLoaded(tab.id, (now) =>
                elementScan(now, { ...msg, screenshot: false, fallback: toolsScanFallback, watch, stage }), stage);
            } else {
              stage.at = "the tab to come to the front";
              await chrome.tabs.update(tab.id, { active: true });
              await new Promise((r) => setTimeout(r, 300));
              result = await toolsScanLoaded(tab.id, (now) =>
                elementScan({ ...now, active: true }, { ...msg, fallback: toolsScanFallback, watch, stage }), stage);
            }
          }
        } catch (e) {
          // The tab moved on during the read to a page no extension may read (a redirect
          // that landed on the Web Store): that page's scan instead of the error.
          const now = await chrome.tabs.get(tab.id).catch(() => null);
          const gone = now && [now.url, now.pendingUrl].find((u) => u && toolsUnreachable(u));
          if (gone) {
            result = toolsChromePageScan({ ...now, url: gone });
            break;
          }
          // A read that ran out of time (the screenshot, a frame): a page that does not
          // answer a cheap question within TOOLS_FROZEN_MS either froze during the read,
          // and is opened again (browser.rs page_froze).
          stage.at = "the page to answer after a failed read";
          if (/timed out/i.test(String((e && e.message) || e)) && toolsOurs.has(tab.id) &&
              !toolsDialogs.has(tab.id) && !(await toolsAnswers(tab.id, TOOLS_FROZEN_MS))) {
            toolsReopen(tab.id, "froze").catch(() => {});
          }
          // The page crashed or froze under the read and is being opened again: the agent
          // side hears which tab took its place before it hears of this failure.
          stage.at = "the tab opened again in place of a frozen or crashed one";
          await toolsAwaitReopen(tab.id);
          throw e;
        } finally {
          watch.stop();
        }
        break;
      }
      case "tabs":
        result = await toolsAgentTabs();
        break;
      default:
        result = await toolsHandle(msg, line);
        if (result === undefined) throw new Error(`unknown request: ${msg.type}`);
    }
    reply = { id: msg.id, result };
  } catch (e) {
    reply = { id: msg.id, error: String((e && e.message) || e) };
  }
  clearTimeout(deadline);
  if (stage.late) return; // answered at the deadline: this late answer is dropped
  // One beat, so what the request set off and the debugger has already reported (a
  // dialog the page opened on this click) is sent as a notice BEFORE the reply, and
  // lands on this action's result rather than the next one's.
  await new Promise((r) => setTimeout(r, 0));
  send(line, reply);
}

// An open socket keeps the service worker alive; the keepalive makes sure it stays open.
// With nobody on the line Chrome would put the worker to sleep after 30 s and the
// dialling would stop, so a later run (bridge.rs take_chrome) would find no one: an
// extension API call every 20 s keeps it awake instead, since Chrome gives a worker
// more time for each one.
setInterval(() => {
  let any = false;
  for (const l of lines.values()) {
    if (l.ws && l.ws.readyState === WebSocket.OPEN) {
      l.ws.send(JSON.stringify({ type: "keepalive" }));
      any = true;
    }
  }
  if (!any) chrome.runtime.getPlatformInfo(() => {});
}, 20000);

connect();

// ============================================================ the chat (sidepanel.js)

// The toolbar icon opens the chat (sidepanel.html) in Chrome's side panel, on the
// window's right: the extension has no popup. A Chrome before 116 has no such setting:
// there the panel opens from Chrome's own side panel menu.
if (chrome.sidePanel && chrome.sidePanel.setPanelBehavior) {
  chrome.sidePanel.setPanelBehavior({ openPanelOnActionClick: true })
    .catch((e) => console.warn("AutoCuaBridge: the icon cannot open the chat panel:", e));
}

// The side panel's Send (a task, with the panel's session), its provider and model
// menus, a key typed in at Insert key (or Google's Vertex region and project ID) or
// deleted with the bin, its look at its task
// (status), its History (a status with `history`: its saved chats; with `open`: one of
// them, to show again; with `download`: one of them written to the Downloads folder), the
// data a task scraped (a status with `scrape`, for its preview: meta_data.js) and
// its Stop go to the app over its own line (bridge.rs idle_bridge_requests), runs or no
// runs, and to no other: the app answers whether the task started (in which session,
// and its number), every provider with its models, whether the key was saved or
// deleted, whether the task runs or how it ended (its reply), the chats, where the file
// went, or that it stops. Only this extension's own pages may send them.
// The panel asks as it opens, so up to 2 s is given for the line to come up.
chrome.runtime.onMessage.addListener((msg, sender, sendResponse) => {
  if (!msg || !["chat", "models", "key", "status", "stop"].includes(msg.type)) return false;
  if (sender.id !== chrome.runtime.id || !String(sender.url || "").startsWith(chrome.runtime.getURL(""))) return false;
  const session_id = typeof msg.session_id === "string" ? msg.session_id : null;
  const payload = msg.type === "models" ? { type: "models" }
    : msg.type === "key" ? { type: "key", provider: String(msg.provider || ""), key: String(msg.key || ""), delete: msg.delete === true,
        vertex: msg.vertex ? { project_id: String(msg.vertex.project_id || ""), location: String(msg.vertex.location || "") } : null }
    : msg.type === "status" ? { type: "status", session_id, history: msg.history === true, open: msg.open === true, download: msg.download === true,
        scrape: typeof msg.scrape === "string" ? msg.scrape : null }
    : msg.type === "stop" ? { type: "stop", session_id }
    : { type: "chat", text: String(msg.text || ""), provider: msg.provider || null, model: msg.model || null,
        speed: msg.speed === "fast" ? "fast" : "quality",
        thinking: typeof msg.thinking === "string" ? msg.thinking : null, session_id };
  bridgeRequest(payload, 10000, 2000, true).then(
    (result) => sendResponse({ ok: true, result }),
    (e) => sendResponse({ ok: false, error: String((e && e.message) || e) }));
  return true; // sendResponse is called later
});

// ============================================================ Include tab (sidepanel.js)

// The side panel's Include tab: the tab on show in the panel's window goes into the
// AutoCua group, for the agent (tools.js toolsInclude). Only this extension's own pages
// may ask.
chrome.runtime.onMessage.addListener((msg, sender, sendResponse) => {
  if (!msg || msg.type !== "include_tab") return false;
  if (sender.id !== chrome.runtime.id || !String(sender.url || "").startsWith(chrome.runtime.getURL(""))) return false;
  toolsInclude(Number(msg.windowId)).then(
    (result) => sendResponse({ ok: true, result }),
    (e) => sendResponse({ ok: false, error: String((e && e.message) || e) }));
  return true; // sendResponse is called later
});

// ============================================================ Scan (sidepanel.js)

// The side panel's Scan button: scan the page beside the panel with the extension's own
// scanner, hand the result to the agent side over the bridge (a run's line or the hand
// test's when one is on, else the app's own), which writes it under debug/iteration_N/ the way
// element.rs writes its DEBUG output (bridge.rs stash, bridge_test.rs), and give the
// panel the result with the timings and where it went.
chrome.runtime.onMessage.addListener((msg, sender, sendResponse) => {
  if (!msg || msg.type !== "scan") return false;
  panelScan().then(sendResponse, (e) => sendResponse({ ok: false, error: String((e && e.message) || e) }));
  return true; // sendResponse is called later
});

// The page to scan: the active tab of the window in front or, when that is this
// extension's own page (the panel opened as a tab), the web page used last there.
async function pageToScan() {
  const [active] = await chrome.tabs.query({ active: true, lastFocusedWindow: true });
  if (!active) throw new Error("no active tab");
  if (!active.url || !active.url.startsWith(chrome.runtime.getURL(""))) return active;
  const pages = await chrome.tabs.query({ windowId: active.windowId, url: ["http://*/*", "https://*/*", "file://*/*"] });
  pages.sort((a, b) => (b.lastAccessed || 0) - (a.lastAccessed || 0));
  if (!pages.length) throw new Error("open a web page in this window first");
  return pages[0];
}

async function panelScan() {
  const tab = await pageToScan();
  // captureVisibleTab needs the page in front; put it there for the scan if it is not
  let back = null;
  if (!tab.active) {
    const [cur] = await chrome.tabs.query({ active: true, windowId: tab.windowId });
    back = cur ? cur.id : null;
    await chrome.tabs.update(tab.id, { active: true });
    await new Promise((r) => setTimeout(r, 400));
  }
  let result;
  try {
    result = await elementScan({ ...tab, active: true });
  } finally {
    if (back !== null) await chrome.tabs.update(back, { active: true }).catch(() => {});
  }
  const out = { ok: true, result, saved: null, save_error: null };
  try {
    out.saved = await bridgeRequest({
      type: "save",
      url: result.url,
      summary: result.summary,
      timings: result.timings,
      tree: result.tree,
      hits: result.hits,
      dpr: result.dpr,
      screenshot: result.screenshot,
    });
  } catch (e) {
    out.save_error = String((e && e.message) || e);
  }
  return out;
}
