// AutoCuaBridge: the tools, extension side.
//
// The browser half of the agent's tools, for the tools in AutoCua/browser/controller to
// run through this extension instead of a debugging port. The tool itself stays in
// Rust (ids, messages, the cursor choreography, batches): a tool there sends one
// request here for the part that touches the browser, and this file does what the
// Rust tool does over CDP, with the same commands and the same parameters:
//
//   click, input, keyboard, scroll,  trusted input through chrome.debugger: the same
//   ground_click, ground_drag        Input.* commands as controller/{click,input,
//                                    keyboard,scroll,ground}/service.rs
//   run_script                       Runtime.evaluate through chrome.debugger, exempt
//                                    from the page's CSP like the real tool (controller/
//                                    run_script/service.rs)
//   navigate, reload, history        Page.* through chrome.debugger: errorText and the
//                                    load event, as controller/tab/service.rs
//   new_tab, activate, wait_load,    chrome.tabs; a tab is shown by activating it in its
//   close_tab, tabs                  window, which never brings the window forward
//   blank_page                       Page.setDocumentContent, as browser.rs show_blank_page
//   settle, scroll_probe, cursor,    chrome.scripting in the extension's own world:
//   glow                             browser.rs settle_after_action, scroll_probe and the
//                                    cursor calls; the glow overlay (connector/glow) is a
//                                    content script here instead of a document-start
//                                    script registered over CDP
//   dialog                           Page.handleJavaScriptDialog: the model's answer to an
//                                    alert, confirm or prompt left open (controller/dialog)
//   release                          let the browser go (glow off, debugger off)
//
// The debugger is attached to a tab the first time the agent drives it (activate,
// new_tab) and stays attached while the agent runs, like the CDP session browser.rs
// holds per tab: Page.enable from then on means every JavaScript dialog is heard the
// moment it opens. An alert, a confirm or a prompt is left for the model, which sees it
// in place of the page and answers it with `dialog`, and nothing else goes into that
// frozen page meanwhile (toolsDialogs); a "Leave site?" is answered at once and reported
// as a notice. While it is attached Chrome shows its own "started debugging this browser"
// bar. Its Cancel button is the person taking the browser back: nothing is attached
// again until the agent side starts a new run, and every action that needs the
// debugger says so to the model. When the agent side goes away without a release
// (Ctrl-C, killed, crashed), background.js lets the browser go the same way the moment
// its socket closes (toolsLetGo). A tab of the agent's whose page froze (silent for
// TOOLS_FROZEN_MS) or crashed is closed and the same page opened again in its place
// (toolsReopen). Errors carry the same text as the Rust tools, so the model reads the
// same message in both modes.

// ============================================================ the debugger

const TOOLS_PROTOCOL = "1.3";
/// The Rust tools' per-call timeout for an input or page command (controller/*: 5.0).
const TOOLS_RPC_MS = 5000;
/// controller/tab/service.rs LOAD_TIMEOUT: how long a navigation waits for the load event.
const TOOLS_LOAD_MS = 30000;

const toolsAttached = new Set();
const toolsAttaching = new Map();
/// Set when the person presses Cancel on Chrome's debugging bar; cleared when the agent
/// side lets go (release) or a new run connects (background.js).
let toolsStoppedByPerson = false;
const TOOLS_STOPPED = "the person pressed Cancel on Chrome's \"started debugging this browser\" bar, " +
  "which takes the browser back from the agent, so this action did not run. Do not retry it: " +
  "finish with `done` and tell them where the task stands";

function toolsReset() {
  toolsStoppedByPerson = false;
  toolsReopenedUrls.clear();
  toolsReopenedTabs.clear();
}
/// tabId -> the load waiters of that tab (toolsLoadWaiter).
const toolsLoadWaiters = new Map();
/// Popups (alerts, confirms, prompts) open right now, by tab id: their opening event's params (type,
/// message, defaultPrompt). The page is frozen until one is answered (the `dialog`
/// request), so nothing is sent into it meanwhile (toolsUnlessDialog); browser.rs keeps
/// the same in its Cdp `dialogs`.
const toolsDialogs = new Map();
/// tabId -> the calls out on that tab, told when a popup opens there.
const toolsDialogWaiters = new Map();
/// browser.rs DIALOG_OPEN, verbatim.
const TOOLS_DIALOG_OPEN = "a popup (a JavaScript alert, confirm or prompt) is open on that tab " +
  "and freezes the page until it is answered: answer it with `dialog` first";
/// background.js: tells the agent side when a popup opens on a tab (params) or closes
/// (null), so it shows the popup in place of the page without asking.
let toolsOnDialog = null;

/// `work` (a promise of something done in the tab), unless a popup holds that tab or opens
/// there first: then `onOpen()` answers instead, since `work` would wait for the popup.
function toolsUnlessDialog(tabId, work, onOpen) {
  if (toolsDialogs.has(tabId)) {
    work.catch(() => {});
    return Promise.resolve().then(onOpen);
  }
  let told = null;
  const opened = new Promise((resolve, reject) => {
    told = () => {
      try { resolve(onOpen()); } catch (e) { reject(e); }
    };
    const set = toolsDialogWaiters.get(tabId) || new Set();
    set.add(told);
    toolsDialogWaiters.set(tabId, set);
  });
  return Promise.race([work, opened]).finally(() => {
    const set = toolsDialogWaiters.get(tabId);
    if (set) {
      set.delete(told);
      if (!set.size) toolsDialogWaiters.delete(tabId);
    }
  });
}

/// Tabs this side is closing (close_tab): the "Leave site?" one asks for is the agent's own
/// doing, answered without a notice, as a debugging port closes a tab without asking.
const toolsClosing = new Set();

/// Forget a tab's popup: answered, closed with its tab, or no longer ours to see.
function toolsDialogGone(tabId) {
  if (toolsDialogs.delete(tabId) && toolsOnDialog) toolsOnDialog(tabId, null);
}
/// Things the browser did behind the agent's back, in the words the model should read
/// (browser.rs notice()); background.js sends each one on as it happens, and the agent
/// side keeps them for the next tool result (and drops a repeat still waiting there).
let toolsOnNotice = null;
/// background.js: whether a line is the only agent on the line (toolsLetGo).
let toolsLastLine = () => true;

/// `tabId`: the tab the notice is about, so it reaches the agent driving it; none for the
/// browser as a whole (every agent hears it).
function toolsNotice(text, tabId) {
  if (toolsOnNotice) toolsOnNotice(text, tabId);
}

const toolsSleep = (ms) => new Promise((r) => setTimeout(r, ms));

function toolsErr(e) {
  return String((e && e.message) || e);
}

/// How long the setup after an attach (Page.enable, focus emulation) may hold up the call
/// that asked for it. Both wait for the page's main thread: on a page busy with a long
/// loop they stayed unanswered for as long as it was busy, and then while the alert it
/// opened was up (measured: activate unanswered after 30 s; 0-13 ms on other pages), and
/// the call that attached waited with them: activate, new_tab, or the scan's picture
/// through the debugger.
const TOOLS_ATTACH_MS = 2000;

/// Attach the debugger to a tab once, and turn on what browser.rs turns on per session
/// (Cdp::attach): Page events, so navigations and dialogs are heard, and focus emulation,
/// so a tab driven in the background believes it is focused.
async function toolsAttach(tabId) {
  if (toolsStoppedByPerson) throw new Error(TOOLS_STOPPED);
  if (toolsAttached.has(tabId)) return;
  if (toolsAttaching.has(tabId)) return toolsAttaching.get(tabId);
  const p = (async () => {
    try {
      await chrome.debugger.attach({ tabId }, TOOLS_PROTOCOL);
    } catch (e) {
      // Already attached by an earlier worker that was not told: carry on with it.
      if (/already attached/i.test(toolsErr(e))) {
        // fall through
      } else if (/Cannot access|Cannot attach/i.test(toolsErr(e))) {
        // One of Chrome's own pages: no extension may act on it.
        const tab = await chrome.tabs.get(tabId).catch(() => null);
        const url = tab ? tab.url || tab.pendingUrl || "this tab" : "this tab";
        if (toolsWebStore(url)) throw new Error(`${TOOLS_WEB_STORE}. Leave it with navigate_tab back, update_tab or new_tab`);
        throw new Error(`${url} is a Chrome page, which an extension cannot act on: go to a web page with update_tab or new_tab`);
      } else {
        throw e;
      }
    }
    toolsAttached.add(tabId);
    // Past TOOLS_ATTACH_MS both stay on their way and the call goes on: Chrome carries
    // them out once the page is free, and dialogs are heard meanwhile (measured: an alert
    // opened at the end of an 8 s loop reached the agent side with Page.enable still
    // unanswered).
    const setup = (async () => {
      await chrome.debugger.sendCommand({ tabId }, "Page.enable").catch(() => {});
      await chrome.debugger.sendCommand({ tabId }, "Emulation.setFocusEmulationEnabled", { enabled: true }).catch(() => {});
    })();
    await elementWithin(setup, TOOLS_ATTACH_MS, () => {});
  })();
  toolsAttaching.set(tabId, p);
  try {
    await p;
  } finally {
    toolsAttaching.delete(tabId);
  }
}

async function toolsDetach(tabId) {
  toolsAttached.delete(tabId);
  toolsDialogGone(tabId);
  await chrome.debugger.detach({ tabId }).catch(() => {});
}

/// One CDP command on a tab, with the Rust tools' timeout; the message of a failure is
/// "<method>: <reason>", and a command that never answers reads "timed out", which the
/// run_script port below keys on like the Rust one does.
async function toolsCdp(tabId, method, params = {}, timeoutMs = TOOLS_RPC_MS) {
  // A popup holds the page: nothing sent into it is answered until the popup
  // is (browser.rs rpc), so the call fails at once. Answering the popup is the one that goes.
  // The release of a key or button whose press opened the popup counts as done (browser.rs).
  const held = method !== "Page.handleJavaScriptDialog";
  if (held && toolsDialogs.has(tabId)) {
    const release = (method === "Input.dispatchKeyEvent" && params.type === "keyUp") ||
      (method === "Input.dispatchMouseEvent" && params.type === "mouseReleased");
    if (release) return {};
    throw new Error(`${method}: ${TOOLS_DIALOG_OPEN}`);
  }
  await toolsAttach(tabId);
  let timer = null;
  const late = new Promise((_, reject) => {
    timer = setTimeout(() => reject(new Error(`${method}: timed out after ${timeoutMs / 1000}s`)), timeoutMs);
  });
  try {
    const sent = chrome.debugger.sendCommand({ tabId }, method, params);
    // A popup that opens while this is out: an input event was delivered (it is what
    // opened the popup), so it counts as done; anything else fails like a later call.
    const answer = held
      ? toolsUnlessDialog(tabId, sent, () => {
        if (method.startsWith("Input.")) return {};
        throw new Error(`${method}: ${TOOLS_DIALOG_OPEN}`);
      })
      : sent;
    return await Promise.race([answer, late]);
  } catch (e) {
    const m = toolsErr(e);
    if (m === TOOLS_STOPPED || / is a Chrome page, /.test(m)) throw e;
    throw new Error(m.startsWith(method) ? m : `${method}: ${m}`);
  } finally {
    clearTimeout(timer);
  }
}

/// A wait for this tab's next load event, armed BEFORE the navigation is sent so the
/// event cannot slip past (tab/service.rs clears the buffered ones, then navigates, then
/// waits). Resolves true on the event, false when the wait lapses: a lapse is not an
/// error, the scan settles the page again before it is read.
function toolsLoadWaiter(tabId, timeoutMs = TOOLS_LOAD_MS) {
  let set = toolsLoadWaiters.get(tabId);
  if (!set) toolsLoadWaiters.set(tabId, (set = new Set()));
  let done = null;
  const promise = new Promise((resolve) => {
    let timer = null;
    done = (ok) => {
      set.delete(done);
      clearTimeout(timer);
      resolve(ok);
    };
    timer = setTimeout(() => done(false), timeoutMs);
    set.add(done);
  });
  return { promise, cancel: () => done(false) };
}

chrome.debugger.onEvent.addListener((source, method, params) => {
  const tabId = source.tabId;
  // The load event, or a main-frame restore from the back/forward cache: a restored
  // page comes back whole and fires no load event (browser.rs wait_loaded).
  const restored = method === "Page.frameNavigated" && params && params.type === "BackForwardCacheRestore" &&
    params.frame && !params.frame.parentId;
  if (method === "Page.loadEventFired" || restored) {
    for (const done of [...(toolsLoadWaiters.get(tabId) || [])]) done(true);
    return;
  }
  if (method === "Page.javascriptDialogOpening") {
    // browser.rs note_dialog: an alert, a confirm or a prompt is left for the model (the
    // page frozen behind it); a "Leave site?" is answered at once and told to the model.
    const kind = (params && params.type) || "dialog";
    if (kind !== "beforeunload") {
      toolsDialogs.set(tabId, params);
      for (const told of [...(toolsDialogWaiters.get(tabId) || [])]) told();
      if (toolsOnDialog) toolsOnDialog(tabId, params);
      return;
    }
    const text = ((params && params.message) || "").trim();
    chrome.debugger.sendCommand({ tabId }, "Page.handleJavaScriptDialog", { accept: true }).catch(() => {});
    if (kind === "beforeunload" && toolsClosing.has(tabId)) return;
    toolsNotice(text
      ? `the page opened a JavaScript ${kind} saying "${text}" and it was accepted`
      : `the page opened a JavaScript ${kind} and it was accepted`, tabId);
    return;
  }
  if (method === "Page.javascriptDialogClosed") {
    toolsDialogGone(tabId);
    return;
  }
  if (method === "Inspector.targetCrashed") {
    // browser.rs recover_tab: the tab is closed and its page opened again.
    toolsReopen(tabId, "crashed").catch(() => {});
  }
});

chrome.debugger.onDetach.addListener((source, reason) => {
  toolsAttached.delete(source.tabId);
  for (const done of [...(toolsLoadWaiters.get(source.tabId) || [])]) done(false);
  if (reason === "canceled_by_user" && !toolsStoppedByPerson) {
    toolsStoppedByPerson = true;
    toolsNotice("the person pressed Cancel on Chrome's \"started debugging this browser\" bar and " +
      "took the browser back: actions on pages will not run again in this run. Finish with `done` " +
      "and tell them where the task stands");
  }
});

chrome.tabs.onRemoved.addListener((tabId) => {
  toolsAttached.delete(tabId);
  toolsOurs.delete(tabId);
  toolsRingHrefs.delete(tabId);
  toolsRingShown.delete(tabId);
  for (const [l, id] of [...toolsRinged]) if (id === tabId) toolsRinged.delete(l);
  toolsRingBlink();
  toolsReopenedTabs.delete(tabId);
  toolsOpenedBy.delete(tabId);
  toolsFreshTabs.delete(tabId);
  if (toolsGiven === tabId) toolsGiven = null;
  for (const done of [...(toolsLoadWaiters.get(tabId) || [])]) done(false);
  toolsLoadWaiters.delete(tabId);
  toolsDialogGone(tabId);
});

// ============================================================ mouse (click/service.rs)

function toolsCentre(rect) {
  const [x, y, w, h] = rect;
  return [x + w / 2, y + h / 2];
}

/// click/service.rs button(): one press or release at a point.
function toolsButton(tabId, kind, x, y, count) {
  return toolsCdp(tabId, "Input.dispatchMouseEvent", {
    type: kind, x, y, button: "left", clickCount: count, buttons: kind === "mousePressed" ? 1 : 0,
  });
}

/// click/service.rs press(): move, then press and release on the centre of `rect` (CSS
/// px); a double click is one gesture with a rising clickCount; `holdSeconds` keeps the
/// button down (hold_click).
async function toolsPress(tabId, rect, holdSeconds, times) {
  const [x, y] = toolsCentre(rect);
  await toolsCdp(tabId, "Input.dispatchMouseEvent", { type: "mouseMoved", x, y, buttons: 0 });
  const n = Math.min(Math.max(Math.trunc(times) || 1, 1), 2);
  const hold = Math.max(Number(holdSeconds) || 0, 0) * 1000;
  for (let i = 1; i <= n; i++) {
    await toolsButton(tabId, "mousePressed", x, y, i);
    if (hold > 0) await toolsSleep(hold);
    await toolsButton(tabId, "mouseReleased", x, y, i);
  }
}

// ============================================================ typing (input/service.rs)

/// input/service.rs FOCUS_WAIT_MS (= ACTION_SETTLE_CAP_MS).
const TOOLS_FOCUS_WAIT_MS = 600;

/// input/service.rs FOCUS_HOLDER, verbatim.
const TOOLS_FOCUS_HOLDER = "(function () {" +
  "var a = document.activeElement;" +
  "while (a && a.shadowRoot && a.shadowRoot.activeElement) a = a.shadowRoot.activeElement;" +
  "if (!a) return 'nothing';" +
  "var t = a.tagName, ty = (a.getAttribute('type') || '').toLowerCase();" +
  "if (t === 'INPUT' && !/^(button|submit|reset|checkbox|radio|file|image|range|color|hidden)$/.test(ty)) return '';" +
  "if (t === 'TEXTAREA' || t === 'IFRAME' || a.isContentEditable === true) return '';" +
  "var role = a.getAttribute('role');" +
  "return t.toLowerCase() + (ty ? '[type=' + ty + ']' : role ? '[role=' + role + ']' : '');" +
  "})()";

/// input/service.rs IN_FRAME, verbatim: the vault's test answers it when an iframe holds
/// the focus, and its field test is asked again inside that frame (toolsInFrames).
const TOOLS_IN_FRAME = "<frame>";

/// How long the frames get to answer toolsFrameFocus: a frame that never runs a script
/// (an ad slot's javascript:false src) holds the whole call, as it holds a scan's read.
const TOOLS_FRAMES_MS = 2000;

/// The vault's field test (vault/service.rs focus_check, below its site line), run in
/// every frame of the tab at once, another site's frame included. Each frame answers where
/// it sits (its index in its parent's frames at each level, "" for the page) and, when an
/// iframe of its own has the focus, which of its frames that is.
function toolsFrameFocus(password, inFrame) {
  var path = [], w = window;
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
  var a = document.activeElement;
  while (a && a.shadowRoot && a.shadowRoot.activeElement) a = a.shadowRoot.activeElement;
  var child = -1, answer;
  if (!a) {
    answer = "nothing";
  } else {
    var t = a.tagName, ty = (a.getAttribute("type") || "").toLowerCase();
    var what = t.toLowerCase() + (ty ? "[type=" + ty + "]" : "");
    if (t === "IFRAME" || t === "FRAME") {
      answer = inFrame;
      for (var j = 0; j < window.frames.length; j++) if (window.frames[j] === a.contentWindow) { child = j; break; }
    } else if (password) {
      answer = t === "INPUT" && a.type === "password" ? "" : what + ", and a saved password goes only into a password field";
    } else if (t === "INPUT" && !/^(button|submit|reset|checkbox|radio|file|image|range|color|hidden)$/.test(ty)) {
      answer = "";
    } else if (t === "TEXTAREA" || a.isContentEditable === true) {
      answer = "";
    } else {
      var role = a.getAttribute("role");
      answer = what + (!ty && role ? "[role=" + role + "]" : "");
    }
  }
  return { path: path.join("."), child: child, answer: answer };
}

/// input/service.rs in_frames(), the extension's way: the field test's answer inside the
/// frame that holds the focus, followed down from the page frame by frame. Another site's
/// frame runs in a process the tab's debugger session does not reach, so the test goes in
/// as a script, the way a scan reads every frame (element.js). null when the frames could
/// not be read, or the page's focus is no longer on a frame (the next look decides).
async function toolsInFrames(tabId, password) {
  if (typeof password !== "boolean") return null; // an older vault sent no field test
  const ran = chrome.scripting.executeScript({
    target: { tabId, allFrames: true }, injectImmediately: true, func: toolsFrameFocus, args: [password, TOOLS_IN_FRAME],
  });
  const results = await Promise.race([ran.catch(() => null), toolsSleep(TOOLS_FRAMES_MS).then(() => null)]);
  if (!results) return null;
  const at = new Map();
  for (const r of results) if (r && r.result && typeof r.result.path === "string") at.set(r.result.path, r.result);
  let here = at.get("");
  if (!here || here.answer !== TOOLS_IN_FRAME) return null;
  for (let hop = 0; hop < 4; hop++) {
    if (here.child < 0) return null;
    here = at.get(here.path === "" ? String(here.child) : `${here.path}.${here.child}`);
    if (!here) return null;
    if (here.answer !== TOOLS_IN_FRAME) return here.answer;
  }
  return null;
}

/// input/service.rs focus_elsewhere(): null when a field has focus (or the page could
/// not say), else what has it, after waiting up to TOOLS_FOCUS_WAIT_MS for it to land.
/// `check` is the vault's stricter test when it sends one (controller/vault), else ours;
/// the vault's fails closed, so a page that could not say takes nothing from it, and
/// when it answers TOOLS_IN_FRAME the field test runs inside the frame (`password`: the
/// vault's value is a password).
async function toolsFocusElsewhere(tabId, check, password) {
  const deadline = performance.now() + TOOLS_FOCUS_WAIT_MS;
  for (;;) {
    let holder = null;
    try {
      const r = await toolsCdp(tabId, "Runtime.evaluate", { expression: check || TOOLS_FOCUS_HOLDER, returnByValue: true });
      holder = r && r.result && typeof r.result.value === "string" ? r.result.value : null;
    } catch (e) {
      holder = null;
    }
    if (holder === null && check) holder = "a page the vault could not check";
    if (holder === TOOLS_IN_FRAME) {
      try {
        holder = await toolsInFrames(tabId, password);
      } catch (e) {
        holder = null;
      }
      if (holder === null) holder = "a page inside the page that the vault could not read";
    }
    if (!holder) return null;
    if (performance.now() >= deadline) return holder;
    await toolsSleep(30);
  }
}

/// input/service.rs key(): one key down + up; `text` is what the key inserts.
async function toolsKey(tabId, key, vk, text) {
  for (const kind of ["keyDown", "keyUp"]) {
    const p = { type: kind, key, code: key, windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk };
    if (kind === "keyDown" && text) p.text = text;
    await toolsCdp(tabId, "Input.dispatchKeyEvent", p);
  }
}

/// input/service.rs type_into_rect(): focus the field with a click (twice for a box that
/// only wakes up on the first), select all through Chrome's editing channel, replace the
/// selection in one insertText (a Backspace when there is nothing to type), Enter when asked.
async function toolsTypeInto(tabId, rect, text, enter, check, password) {
  await toolsPress(tabId, rect, 0, 1);
  if ((await toolsFocusElsewhere(tabId, check, password)) !== null) {
    await toolsPress(tabId, rect, 0, 1);
    const what = await toolsFocusElsewhere(tabId, check, password);
    if (what !== null) {
      throw new Error(`the field did not take focus, nothing typed: focus is on ${what}. ` +
        "Something may be covering it, or it is not a text field");
    }
  }
  await toolsCdp(tabId, "Input.dispatchKeyEvent", {
    type: "keyDown", key: "a", code: "KeyA", windowsVirtualKeyCode: 65, nativeVirtualKeyCode: 65, commands: ["selectAll"],
  });
  await toolsCdp(tabId, "Input.dispatchKeyEvent", {
    type: "keyUp", key: "a", code: "KeyA", windowsVirtualKeyCode: 65, nativeVirtualKeyCode: 65,
  });
  if (!text) await toolsKey(tabId, "Backspace", 8, "");
  else await toolsCdp(tabId, "Input.insertText", { text });
  if (enter) await toolsKey(tabId, "Enter", 13, "\r");
}

// ============================================================ keys (keyboard/service.rs)

const TOOLS_ALT = 1, TOOLS_CTRL = 2, TOOLS_META = 4, TOOLS_SHIFT = 8;

/// keyboard/service.rs NAMED: aliases, DOM key, DOM code, virtual key code, inserted text.
const TOOLS_NAMED = [
  [["esc", "escape"], "Escape", "Escape", 27, ""],
  [["enter", "return"], "Enter", "Enter", 13, "\r"],
  [["tab"], "Tab", "Tab", 9, ""],
  [["space"], " ", "Space", 32, " "],
  [["backspace"], "Backspace", "Backspace", 8, ""],
  [["delete", "del"], "Delete", "Delete", 46, ""],
  [["up"], "ArrowUp", "ArrowUp", 38, ""],
  [["down"], "ArrowDown", "ArrowDown", 40, ""],
  [["left"], "ArrowLeft", "ArrowLeft", 37, ""],
  [["right"], "ArrowRight", "ArrowRight", 39, ""],
  [["home"], "Home", "Home", 36, ""],
  [["end"], "End", "End", 35, ""],
  [["pageup", "pgup"], "PageUp", "PageUp", 33, ""],
  [["pagedown", "pgdn"], "PageDown", "PageDown", 34, ""],
  ...Array.from({ length: 12 }, (_, i) => [[`f${i + 1}`], `F${i + 1}`, `F${i + 1}`, 112 + i, ""]),
];
/// keyboard/service.rs PUNCTUATION: the characters on a key (plain, shifted), code, vk.
const TOOLS_PUNCTUATION = [
  ["`~", "Backquote", 192], ["-_", "Minus", 189], ["=+", "Equal", 187], ["[{", "BracketLeft", 219],
  ["]}", "BracketRight", 221], ["\\|", "Backslash", 220], [";:", "Semicolon", 186], ["'\"", "Quote", 222],
  [",<", "Comma", 188], [".>", "Period", 190], ["/?", "Slash", 191],
];
const TOOLS_SHIFTED_DIGITS = ")!@#$%^&*(";
const TOOLS_MODIFIERS = [
  [["shift"], "Shift", "ShiftLeft", 16, TOOLS_SHIFT],
  [["ctrl", "control"], "Control", "ControlLeft", 17, TOOLS_CTRL],
  [["alt", "option", "opt"], "Alt", "AltLeft", 18, TOOLS_ALT],
  [["cmd", "command", "meta", "win", "super"], "Meta", "MetaLeft", 91, TOOLS_META],
];

/// keyboard/service.rs resolve(): a name to a key {key, code, vk, text, modifier}, or null.
function toolsResolveKey(name) {
  const named = TOOLS_NAMED.find(([a]) => a.includes(name));
  if (named) return { key: named[1], code: named[2], vk: named[3], text: named[4], modifier: 0 };
  const mod = TOOLS_MODIFIERS.find(([a]) => a.includes(name));
  if (mod) return { key: mod[1], code: mod[2], vk: mod[3], text: "", modifier: mod[4] };
  const chars = [...name];
  if (chars.length !== 1) return null;
  const c = chars[0];
  if (/\s/.test(c) || (c.codePointAt(0) < 32) || c.codePointAt(0) === 127) return null;
  let code = "", vk = 0;
  if (/^[a-zA-Z]$/.test(c)) {
    code = `Key${c.toUpperCase()}`;
    vk = c.toUpperCase().charCodeAt(0);
  } else if (/^[0-9]$/.test(c)) {
    code = `Digit${c}`;
    vk = c.charCodeAt(0);
  } else if (TOOLS_SHIFTED_DIGITS.includes(c)) {
    const i = TOOLS_SHIFTED_DIGITS.indexOf(c);
    code = `Digit${i}`;
    vk = "0".charCodeAt(0) + i;
  } else {
    const p = TOOLS_PUNCTUATION.find(([cs]) => cs.includes(c));
    if (p) [, code, vk] = p;
  }
  return { key: c, code, vk, text: c, modifier: 0 };
}

/// keyboard/service.rs split(): "ctrl+shift+p" to its names; a "+" that begins a key is
/// the plus key itself.
function toolsSplitCombo(combo) {
  const keys = [];
  let cur = "";
  for (const c of combo.replace(/\s+/g, "")) {
    if (c === "+" && cur) {
      keys.push(cur);
      cur = "";
    } else {
      cur += c;
    }
  }
  if (cur) keys.push(cur);
  return keys;
}

/// keyboard/service.rs edit_command(): the editing shortcuts, by Chrome's own names.
function toolsEditCommand(key, held) {
  if ((held & (TOOLS_CTRL | TOOLS_META)) === 0 || (held & TOOLS_ALT) !== 0) return null;
  const shift = (held & TOOLS_SHIFT) !== 0;
  if (key === "a" && !shift) return "selectAll";
  if (key === "c" && !shift) return "copy";
  if (key === "v" && !shift) return "paste";
  if (key === "x" && !shift) return "cut";
  if (key === "z" && !shift) return "undo";
  if ((key === "z" && shift) || (key === "y" && !shift)) return "redo";
  return null;
}

/// keyboard/service.rs event(): one key event carrying the modifiers held at that moment.
async function toolsKeyEvent(tabId, kind, k, held) {
  const shifted = (held & TOOLS_SHIFT) !== 0 && k.key.length === 1 && /^[a-z]$/.test(k.key);
  const key = shifted ? k.key.toUpperCase() : k.key;
  const p = {
    type: kind, key, code: k.code, windowsVirtualKeyCode: k.vk, nativeVirtualKeyCode: k.vk, modifiers: held,
  };
  if (kind === "keyDown") {
    if (k.text && (held & (TOOLS_ALT | TOOLS_CTRL | TOOLS_META)) === 0) p.text = shifted ? key : k.text;
    const cmd = toolsEditCommand(k.key, held);
    if (cmd) p.commands = [cmd];
  }
  await toolsCdp(tabId, "Input.dispatchKeyEvent", p);
}

/// keyboard/service.rs chord(): hold the keys in order, let go in reverse.
async function toolsChord(tabId, keys) {
  let held = 0;
  for (const k of keys) {
    held |= k.modifier;
    await toolsKeyEvent(tabId, "keyDown", k, held);
  }
  for (const k of [...keys].reverse()) {
    held &= ~k.modifier;
    await toolsKeyEvent(tabId, "keyUp", k, held);
  }
}

/// The keys of a `keyboard` request: the Rust tool sends them resolved (`keys`); a
/// request written by hand may send the combo as the model writes it (`value`).
function toolsKeysOf(msg) {
  if (Array.isArray(msg.keys)) {
    return msg.keys.map((k) => ({
      key: String(k.key), code: String(k.code || ""), vk: Number(k.vk) || 0, text: String(k.text || ""),
      modifier: Number(k.modifier) || 0,
    }));
  }
  const combo = String(msg.value || "").trim().toLowerCase();
  const names = toolsSplitCombo(combo);
  if (!names.length) throw new Error("keyboard needs a key in `value` - e.g. \"esc\", \"enter\" or \"ctrl+a\"");
  if (names.length > 3) throw new Error(`'${combo}' has ${names.length} keys - a shortcut is at most 3, joined with '+'`);
  return names.map((n) => {
    const k = toolsResolveKey(n);
    if (!k) throw new Error(`unknown key '${n}' in '${combo}'`);
    return k;
  });
}

// ============================================================ at a point (ground/service.rs)

function toolsPoint(p) {
  if (!Array.isArray(p) || p.length !== 2 || p.some((v) => typeof v !== "number")) {
    throw new Error("the request needs a point: [x, y] in CSS px");
  }
  return p;
}

/// ground/service.rs ask(): one of that file's page tests, its answer.
async function toolsAsk(tabId, expression) {
  const r = await toolsCdp(tabId, "Runtime.evaluate", { expression: String(expression), returnByValue: true }).catch(() => null);
  return r && r.result && typeof r.result.value === "string" ? r.result.value : null;
}

const TOOLS_NO_ANSWER = "!a page that did not answer";

/// ground/service.rs type_text(): "\n" presses Enter and "\t" Tab. Into a "field" the rest goes
/// in whole; anywhere else (`goes`) every character is a key press, and the first one in a
/// cell is given the time to open the cell's editor. After a Tab or Enter the focus is looked
/// at (`next`), and the typing stops where no text goes in, or after `limitMs`: `typed` is how
/// many characters went in before that, `why` what the Rust side makes its message of.
async function toolsTypeText(tabId, text, goes, next, [, openMs, lookMs, limitMs]) {
  const form = goes === "field", started = performance.now(), chars = [...text];
  let run = "", keys = !form, first = true, opens = true;
  const put = async () => {
    if (run) await toolsCdp(tabId, "Input.insertText", { text: run });
    run = "";
  };
  for (let n = 0; n < chars.length; n++) {
    if (performance.now() - started >= limitMs) {
      await put();
      return { opens, typed: n, why: "too long" };
    }
    const c = chars[n];
    const leaves = c === "\n" || c === "\r" || c === "\t";
    const name = c === "\t" ? "tab" : leaves ? "enter" : !keys ? "" : c === " " ? "space" : c;
    const key = name && toolsResolveKey(name);
    if (!key) {
      run += c;
      continue;
    }
    await put();
    await toolsKeyEvent(tabId, "keyDown", key, 0);
    await toolsKeyEvent(tabId, "keyUp", key, 0);
    const pressed = performance.now();
    if (leaves && n + 1 < chars.length) {
      if (!form) await toolsSleep(lookMs);
      for (;;) {
        const now = (await toolsAsk(tabId, next)) ?? TOOLS_NO_ANSWER;
        if (now === "field" || now === "keys") {
          // In a form the next field may want the other way: a date after a name.
          if (form) keys = now === "keys";
          break;
        }
        // The next cell, or the page itself: its editor opens at the next key.
        if (now === "" && !form) break;
        if (performance.now() - pressed >= openMs) return { opens, typed: n + 1, why: now };
        await toolsSleep(lookMs);
      }
    } else if (keys && !leaves && first && opens) {
      for (;;) {
        await toolsSleep(lookMs);
        const now = await toolsAsk(tabId, next);
        opens = now === "field" || now === "keys";
        if (opens || performance.now() - pressed >= openMs) break;
      }
      if (!opens && goes !== "drawn") return { opens, typed: n, why: "no editor" };
    }
    first = leaves;
  }
  await put();
  return { opens };
}

/// ground/service.rs write_at(): click the point and type there. `note`, `ask` and `next` are
/// that file's page test (TYPING_GOES), sent along, as are its waits (`ms`); returns what
/// took the text ("drawn": the page itself; "!what": nothing did, and nothing was typed) and
/// where the typing had to stop, if it did.
async function toolsWriteAt(tabId, msg) {
  const [x, y] = toolsPoint(msg.at);
  const [drawnMs, , lookMs] = msg.ms;
  await toolsAsk(tabId, msg.note);
  await toolsPress(tabId, [x, y, 0, 0], 0, 1);
  const clicked = performance.now();
  let goes;
  for (;;) {
    goes = (await toolsAsk(tabId, msg.ask)) ?? TOOLS_NO_ANSWER;
    const wait = goes === "field" || goes === "keys" ? 0 : goes[0] === "!" ? TOOLS_FOCUS_WAIT_MS : drawnMs;
    if (performance.now() - clicked >= wait) break;
    await toolsSleep(lookMs);
  }
  if (goes[0] === "!") return { goes };
  const { opens, typed, why } = await toolsTypeText(tabId, String(msg.text), goes, msg.next, msg.ms);
  return { goes: opens ? "keys" : goes, typed, why };
}

/// ground/service.rs STEP_SECONDS and NUDGE_PX: one move a frame; the first, small one.
const TOOLS_DRAG_STEP_MS = 16;
const TOOLS_DRAG_NUDGE_PX = 5;

/// ground/service.rs carry(): hold the button at `from`, carry it to `to`, let it go there.
/// `ms`: still at the start, the way over, still at the end. The drawn arrow goes along when
/// there is one (`arrow`), told and never waited for. However it ends, the button is let go.
async function toolsDrag(tabId, from, to, [grab, way, drop], arrow) {
  const mouse = (type, [x, y], down) => {
    const p = { type, x, y, buttons: down ? 1 : 0 };
    if (down || type === "mouseReleased") p.button = "left";
    if (type !== "mouseMoved") p.clickCount = 1;
    return toolsCdp(tabId, "Input.dispatchMouseEvent", p);
  };
  const draw = (op, x, y) => {
    if (arrow) toolsRunInPage(tabId, toolsCursorCall, [op, x, y, ""]).catch(() => {});
  };
  const along = (k) => [from[0] + (to[0] - from[0]) * k, from[1] + (to[1] - from[1]) * k];
  let at = from, failed = null;
  await mouse("mouseMoved", from, false);
  draw("down", null, null);
  try {
    await mouse("mousePressed", from, true);
    await toolsSleep(grab);
    const nudge = Math.min(TOOLS_DRAG_NUDGE_PX / Math.hypot(to[0] - from[0], to[1] - from[1]), 0.5);
    at = along(nudge);
    await mouse("mouseMoved", at, true);
    draw("tap", to[0], to[1]);
    const start = performance.now();
    for (;;) {
      const sent = performance.now();
      const t = Math.min((sent - start) / way, 1);
      // The arrow's own curve, a cubic ease-out: quick off the mark, slow into the drop.
      at = along(Math.max(1 - (1 - t) ** 3, nudge));
      await mouse("mouseMoved", at, true);
      if (t >= 1) break;
      // Chrome answers a move with the frame that showed it: most of the step is over.
      const rest = TOOLS_DRAG_STEP_MS - (performance.now() - sent);
      if (rest > 0) await toolsSleep(rest);
    }
    await toolsSleep(drop);
    // Once more over the target: a drop zone hears "enter" on the first move over it, and
    // says yes to the drop only on the next.
    await mouse("mouseMoved", to, true);
  } catch (e) {
    failed = e;
  }
  await mouse("mouseReleased", at, false).catch((e) => { failed = failed || e; });
  draw("up", null, null);
  if (failed) throw failed;
}

// ============================================================ scrolling (scroll/service.rs)

/// scroll/service.rs wheel(): move the pointer over the centre of `rect`, then turn the
/// wheel by (dx, dy) CSS px; the browser decides which surface takes it.
async function toolsWheel(tabId, rect, dx, dy) {
  const [x, y] = toolsCentre(rect);
  await toolsCdp(tabId, "Input.dispatchMouseEvent", { type: "mouseMoved", x, y, buttons: 0 });
  await toolsCdp(tabId, "Input.dispatchMouseEvent", { type: "mouseWheel", x, y, deltaX: dx, deltaY: dy, buttons: 0 });
}

/// Python's round(): halves go to the even neighbour (browser.rs py_round).
function toolsPyRound(v) {
  const f = Math.floor(v);
  const d = v - f;
  if (d > 0.5) return f + 1;
  if (d < 0.5) return f;
  return f % 2 === 0 ? f : f + 1;
}

/// browser.rs scroll_probe(): where the surfaces under the centre of `rect` sit, as
/// [innerX, innerY, pageX, pageY] from the overlay, else the page's own offsets from
/// Page.getLayoutMetrics; null when neither can be read.
async function toolsScrollProbe(tabId, rect) {
  const [x, y] = toolsCentre(rect);
  try {
    const v = await toolsRunInPage(
      tabId,
      (px, py) => (window.__AutoCuaScrollProbe ? window.__AutoCuaScrollProbe(px, py) : null),
      [Math.round(x * 10) / 10, Math.round(y * 10) / 10],
    );
    if (Array.isArray(v) && v.length === 4) return v;
  } catch (e) {
    // no overlay, or a page the extension cannot script: the layout metrics below
  }
  try {
    const m = await toolsCdp(tabId, "Page.getLayoutMetrics");
    const vp = (m && (m.cssVisualViewport || m.visualViewport)) || {};
    return [-1, -1, toolsPyRound(Number(vp.pageX) || 0), toolsPyRound(Number(vp.pageY) || 0)];
  } catch (e) {
    return null;
  }
}

// ============================================================ scripts (run_script/service.rs)

const TOOLS_MAX_RESULT_CHARS = 30000;
const TOOLS_SCRIPT_TIMEOUT_MS = 10000;

/// run_script/service.rs TO_DATA, verbatim: turns whatever the script produced into data,
/// in the page.
const TOOLS_TO_DATA = `function () {
  const path = new WeakSet();
  const isNode = v => typeof v.nodeType === 'number' && typeof v.nodeName === 'string';
  const conv = (v, depth) => {
    try {
      if (v === undefined || v === null) return null;
      const t = typeof v;
      // A string the script cut through an emoji (.slice) would not parse as JSON.
      if (t === 'string') return typeof v.toWellFormed === 'function' ? v.toWellFormed() : v;
      if (t === 'number' || t === 'boolean') return v;
      if (t === 'bigint' || t === 'symbol') return String(v);
      if (t === 'function') return '<function ' + (v.name || 'anonymous') + '> is not data';
      if (typeof v.document === 'object' && v.window === v) return '<Window> is not data';
      if (isNode(v)) {
        const name = (v.constructor && v.constructor.name) || v.nodeName;
        return '<' + name + (v.id ? '#' + v.id : '') + '> is not data - map it to text/attributes first';
      }
      // Nine: a scrape's answer comes one level down, inside its read's
      // {value, held, last} (window.rs on_screen), with eight of its own.
      if (depth > 9) return '<nested too deep>';
      if (path.has(v)) return '<circular>';
      path.add(v);
      try {
        if (Array.isArray(v) || (typeof v.length === 'number' && typeof v.item === 'function')) {
          return Array.from(v, x => conv(x, depth + 1));
        }
        if (v instanceof Map) return Object.fromEntries(Array.from(v, ([k, x]) => [String(k), conv(x, depth + 1)]));
        if (v instanceof Set) return Array.from(v, x => conv(x, depth + 1));
        if (v instanceof Error) return v.name + ': ' + v.message;
        if (typeof v.toJSON === 'function') return conv(v.toJSON(), depth + 1);
        const out = {};
        for (const k of Object.keys(v)) {
          let x;
          try { x = v[k]; } catch (e) { out[k] = '<unreadable: ' + ((e && e.message) || e) + '>'; continue; }
          out[k] = conv(x, depth + 1);
        }
        return out;
      } finally {
        path.delete(v);
      }
    } catch (e) {
      return '<unreadable: ' + ((e && e.message) || e) + '>';
    }
  };
  const data = conv(this, 0);
  const text = typeof data === 'string' ? data : JSON.stringify(data);
  if (text !== undefined && text.length > __MAX__) return { __cut: text.length, text: text.slice(0, __MAX__) };
  return data;
}`;

/// run_script/service.rs expression_form(): the code as a bare expression, trailing
/// comment lines and a comment after the final semicolon dropped, then the semicolon.
function toolsExpressionForm(code) {
  let s = code.trim();
  for (;;) {
    const t = s.trimEnd();
    const i = t.lastIndexOf("\n");
    if (i >= 0 && t.slice(i + 1).trimStart().startsWith("//")) s = t.slice(0, i);
    else break;
  }
  const i = s.lastIndexOf("//");
  if (i >= 0) {
    const head = s.slice(0, i).trimEnd();
    const tail = s.slice(i);
    if (head.endsWith(";") && !tail.includes("\n") && !/['"`]/.test(tail)) s = head;
  }
  return s.trim().replace(/;+$/, "").trim();
}

/// run_script/service.rs is_expression(): parse with `new Function`, run nothing.
async function toolsIsExpression(tabId, expression) {
  // JSON.stringify leaves U+2028/U+2029 raw; escape them so the literal is a plain
  // one-line JavaScript string on any engine (CodeQL js/bad-code-sanitization).
  const literal = JSON.stringify(`(\n${expression}\n)`)
    .replace(/[\u2028\u2029]/g, (c) => "\\u" + c.charCodeAt(0).toString(16));
  const reply = await toolsCdp(tabId, "Runtime.evaluate", {
    expression: `(new Function(${literal}), true)`, returnByValue: true,
  });
  return !(reply && reply.exceptionDetails);
}

/// run_script/service.rs evaluate(): the code once, in the tab, raced against the page's
/// own timer; the reply in Chrome's shape (exceptionDetails, or result with the object
/// result already turned into data), for the Rust tool to read as it reads CDP's.
async function toolsEvaluate(tabId, code) {
  const expression = toolsExpressionForm(code);
  const body = (await toolsIsExpression(tabId, expression)) ? `(\n${expression}\n)` : `(async () => {\n${code}\n})()`;
  const secs = TOOLS_SCRIPT_TIMEOUT_MS / 1000;
  const raced = `Promise.race([${body}, new Promise((_, reject) => setTimeout(() => ` +
    `reject(new Error('stopped after ${secs}s without finishing - work that never settles')), ` +
    `${TOOLS_SCRIPT_TIMEOUT_MS}))])`;
  let reply;
  try {
    reply = await toolsCdp(tabId, "Runtime.evaluate", {
      expression: raced, returnByValue: false, awaitPromise: true, userGesture: true, timeout: TOOLS_SCRIPT_TIMEOUT_MS,
    }, TOOLS_SCRIPT_TIMEOUT_MS + 5000);
  } catch (e) {
    const m = toolsErr(e);
    if (m.includes("Internal error") || m.includes("timed out")) {
      await toolsCdp(tabId, "Runtime.terminateExecution").catch(() => {});
      throw new Error(`stopped after ${secs}s without finishing - an endless loop`);
    }
    throw e;
  }
  if (reply && reply.exceptionDetails) return reply;
  const oid = reply && reply.result && reply.result.objectId;
  if (oid) {
    const data = await toolsCdp(tabId, "Runtime.callFunctionOn", {
      objectId: oid,
      functionDeclaration: TOOLS_TO_DATA.replaceAll("__MAX__", String(TOOLS_MAX_RESULT_CHARS)),
      returnByValue: true,
    }, 15000);
    await toolsCdp(tabId, "Runtime.releaseObject", { objectId: oid }).catch(() => {});
    return data;
  }
  return reply;
}

// ============================================================ navigation (tab/service.rs)

/// A page the extension can neither script nor attach to: Chrome's own pages, ours, and
/// the Chrome Web Store.
function toolsUnreachable(url) {
  return /^(chrome|chrome-extension|chrome-untrusted|devtools|edge|brave|view-source):/.test(url || "") ||
    toolsWebStore(url);
}

/// browser.rs web_store_url(): the Chrome Web Store, at either of its addresses. The
/// agent may not use it (the tab tools refuse it, a scan shows it as blocked), and no
/// extension may read it or put the debugger on it anyway.
function toolsWebStore(url) {
  let u;
  try {
    u = new URL(url || "");
  } catch (e) {
    return false;
  }
  if (u.protocol !== "http:" && u.protocol !== "https:") return false;
  const host = u.hostname.replace(/\.$/, "").toLowerCase();
  return host === "chromewebstore.google.com" || (host === "chrome.google.com" && /^\/webstore(\/|$)/.test(u.pathname));
}

/// browser.rs WEB_STORE_BLOCKED, verbatim.
const TOOLS_WEB_STORE = "the Chrome Web Store is not allowed: the agent may not open it or install anything from it";

/// Chrome's New Tab page, which browser.rs's blank_url counts as an empty surface.
function toolsNewTabPage(url) {
  return /^(chrome:\/\/newtab\/?|chrome:\/\/new-tab-page\/?|edge:\/\/newtab\/?)$/.test((url || "").trim());
}

/// Chrome refuses to run an extension's script in this page (about:blank, an error page),
/// though the debugger can still reach it.
function toolsScriptingRefused(e) {
  return /Cannot access|error page/i.test(toolsErr(e));
}

/// The tab's next finished load, by Chrome's own tab status: armed before the navigation
/// is sent, so a page that was complete already does not answer for the new one.
function toolsNextLoad(tabId, timeoutMs = TOOLS_LOAD_MS) {
  let done = null;
  const promise = new Promise((resolve) => {
    let timer = null;
    const listener = (id, info) => {
      if (id === tabId && info.status === "complete") done(true);
    };
    done = (ok) => {
      chrome.tabs.onUpdated.removeListener(listener);
      clearTimeout(timer);
      resolve(ok);
    };
    chrome.tabs.onUpdated.addListener(listener);
    timer = setTimeout(() => done(false), timeoutMs);
  });
  return { promise, cancel: () => done(false) };
}

/// Wait until a tab stops loading, by Chrome's own tab status (the load wait for a tab
/// the debugger is not on, and for switch_tab's mid-load tab: browser.rs is_loading).
function toolsWaitStatus(tabId, timeoutMs = TOOLS_LOAD_MS) {
  return new Promise((resolve) => {
    let timer = null;
    const listener = (id, info) => {
      if (id === tabId && info.status === "complete") done(true);
    };
    const done = (ok) => {
      chrome.tabs.onUpdated.removeListener(listener);
      clearTimeout(timer);
      resolve(ok);
    };
    chrome.tabs.onUpdated.addListener(listener);
    timer = setTimeout(() => done(false), timeoutMs);
    chrome.tabs.get(tabId).then((t) => {
      if (t.status === "complete") done(true);
    }, () => done(false));
  });
}

/// tab/service.rs navigate_to(): Page.navigate, a failure read off errorText (Chrome
/// renders its own error page and fires a load event, so the wait alone would call a dead
/// site a success), then the load event. A tab on one of Chrome's own pages cannot take
/// the debugger, so it is sent on its way through the tabs API instead.
async function toolsNavigate(tabId, url) {
  toolsReopenedTabs.delete(tabId);
  const tab = await chrome.tabs.get(tabId);
  if (toolsUnreachable(tab.url || tab.pendingUrl) || toolsUnreachable(url)) {
    const load = toolsNextLoad(tabId);
    try {
      await chrome.tabs.update(tabId, { url });
    } catch (e) {
      load.cancel();
      throw new Error(`could not load ${url}: ${toolsErr(e)}`);
    }
    await load.promise;
    await toolsReattach(tabId);
    return;
  }
  const load = toolsLoadWaiter(tabId);
  let reply;
  try {
    reply = await toolsCdp(tabId, "Page.navigate", { url }, 10000);
  } catch (e) {
    load.cancel();
    throw e;
  }
  if (reply && reply.errorText) {
    load.cancel();
    throw new Error(`could not load ${url}: ${reply.errorText}`);
  }
  await load.promise;
}

/// After the tabs API moved a tab off a page the debugger cannot reach (one of Chrome's
/// pages, the Web Store), the debugger goes back on the page it reached, as toolsNewTab
/// and toolsActivate put it on, so that page's popups are heard and its freezes watched.
async function toolsReattach(tabId) {
  const tab = await chrome.tabs.get(tabId).catch(() => null);
  if (tab && !toolsUnreachable(tab.url || tab.pendingUrl || "")) await toolsAttach(tabId).catch(() => {});
}

/// tab/service.rs reload_tab().
async function toolsReload(tabId) {
  const tab = await chrome.tabs.get(tabId);
  if (toolsUnreachable(tab.url || tab.pendingUrl)) {
    const load = toolsNextLoad(tabId);
    try {
      await chrome.tabs.reload(tabId);
    } catch (e) {
      load.cancel();
      throw e;
    }
    await load.promise;
    await toolsReattach(tabId);
    return;
  }
  const load = toolsLoadWaiter(tabId);
  try {
    await toolsCdp(tabId, "Page.reload", {}, 10000);
  } catch (e) {
    load.cancel();
    throw e;
  }
  await load.promise;
}

/// tab/service.rs step_history(): -1 is back, +1 is forward, refused at the ends.
async function toolsHistory(tabId, delta) {
  const tab = await chrome.tabs.get(tabId);
  if (toolsUnreachable(tab.url || tab.pendingUrl)) {
    // A Chrome page takes no debugger: the tabs API steps the history instead.
    // Chrome refuses it from its own pages (measured on chrome://settings with a web
    // page behind it: "Cannot find a next page in history"), so say what is known.
    const load = toolsNextLoad(tabId);
    try {
      await (delta < 0 ? chrome.tabs.goBack(tabId) : chrome.tabs.goForward(tabId));
    } catch (e) {
      load.cancel();
      throw new Error(`${tab.url || tab.pendingUrl} is a Chrome page, where an extension cannot go ` +
        `${delta < 0 ? "back" : "forward"}: go to a web page with update_tab or new_tab`);
    }
    await load.promise;
    await toolsReattach(tabId);
    return;
  }
  const unreadable = () => new Error("could not read the tab's history");
  const h = await toolsCdp(tabId, "Page.getNavigationHistory");
  const cur = h && Number.isInteger(h.currentIndex) ? h.currentIndex : null;
  const entries = h && Array.isArray(h.entries) ? h.entries : null;
  if (cur === null || !entries) throw unreadable();
  const want = cur + delta;
  if (want < 0 || want >= entries.length) {
    throw new Error(`no page to go ${delta < 0 ? "back" : "forward"} to - this tab is at the ` +
      `${delta < 0 ? "start" : "end"} of its history`);
  }
  const id = entries[want] && entries[want].id;
  if (!Number.isInteger(id)) throw new Error("history entry has no id");
  const load = toolsLoadWaiter(tabId);
  try {
    await toolsCdp(tabId, "Page.navigateToHistoryEntry", { entryId: id }, 10000);
  } catch (e) {
    load.cancel();
    throw e;
  }
  await load.promise;
}

// ============================================================ tabs

/// The window a new tab goes in: the one in front, else the first normal window, else a
/// new one. Named on every chrome.tabs.create: from a worker Chrome falls back to its
/// "current window", and a Chrome left running with every window closed (macOS) has none
/// (measured: "No current window", which ended a run on its first tab). Right after a
/// launch the window can take a moment, so it is waited for before one is made.
///
/// A window made here opens on `url` and comes with that one tab, handed back as `tab`:
/// it is the caller's new tab. A second tab opened beside it left the window showing its
/// own empty tab with the agent's tab behind it, where an agent with a tab of its own
/// (single_tab) never puts it on show: two tabs, and an empty page to look at (measured
/// on Windows, Chrome 157, which stayed running with no window after its last one was
/// closed, so closing the window between two runs was enough).
async function toolsWindow(url) {
  for (let i = 0; i < 12; i++) {
    const all = await chrome.windows.getAll({ windowTypes: ["normal"] }).catch(() => []);
    const front = all.find((w) => w.focused) || all[0];
    if (front) {
      return { id: front.id, tab: null };
    }
    await toolsSleep(250);
  }
  const made = await chrome.windows.create({ url: url || "about:blank", focused: true, type: "normal" });
  return { id: made.id, tab: (made.tabs || [])[0] || null };
}

/// That window's id alone, for the cover (toolsCoverNow), which finds the empty tab itself.
async function toolsWindowId() {
  return (await toolsWindow()).id;
}

/// The window stays the way the person has it: nothing here sizes, moves, maximises,
/// restores or puts it in full screen (owner, 2026-12-21). browser.rs still sends
/// `fullscreen` (run_agent(fullscreen=True)) on new_tab and activate; it is not read here.

/// The agent's tabs in a tab group of their own, purple and named "AutoCua", one in each
/// window, so the person sees which tabs the agent works in and leaves them be (owner,
/// 2026-12-10). Every tab of the agent's (toolsOurs: opened, put on show, opened again)
/// joins its window's group, made with the first one. The group stays when the run lets
/// go, and the next run's tabs join it again. A tab already in a group (one of the
/// person's) is left where it is, and so is a pinned tab. Decoration: never waited on by
/// a tool and never failing one, one tab at a time (toolsGrouping), so two tabs at once
/// make one group, not two.
///
/// The group sits on the left of its window, first after the pinned tabs, with the
/// person's tabs on its right, where Chrome's "+" opens their new ones (owner,
/// 2026-12-10):
///   [pinned] [AutoCua: tab1 tab2] | [the person's tabs] [their new tab] +
/// An agent's new tab goes in at the group's right end (toolsGroupEnd), a window with no
/// group gets one on the left, and a group the person dragged elsewhere goes back to the
/// left when a tab of the agent's next joins it (toolsGroupLeft). A new tab of the
/// person's that Chrome put in the group goes back out to their side (toolsGuard).
const TOOLS_GROUP_TITLE = "AutoCua";
const TOOLS_GROUP_COLOR = "purple";
let toolsGrouping = Promise.resolve();

function toolsGroup(tabId) {
  toolsGrouping = toolsGrouping.then(() => toolsTabEdit(() => toolsGroupOnce(tabId))).catch(() => {});
}

/// Chrome takes no tab edits while the person drags a tab: tried again a moment later.
async function toolsTabEdit(edit) {
  for (let tries = 1; ; tries++) {
    try {
      return await edit();
    } catch (e) {
      if (tries >= 5 || !/dragging/i.test(String((e && e.message) || e))) throw e;
      await toolsSleep(500);
    }
  }
}

async function toolsGroupOnce(tabId) {
  const tab = await chrome.tabs.get(tabId);
  if (tab.pinned || tab.groupId !== chrome.tabGroups.TAB_GROUP_ID_NONE) return;
  const [group] = await chrome.tabGroups.query({ windowId: tab.windowId, title: TOOLS_GROUP_TITLE });
  let id = group && group.id;
  if (group) {
    await chrome.tabs.group({ groupId: group.id, tabIds: [tabId] });
  } else {
    id = await chrome.tabs.group({ tabIds: [tabId], createProperties: { windowId: tab.windowId } });
    await chrome.tabGroups.update(id, { title: TOOLS_GROUP_TITLE, color: TOOLS_GROUP_COLOR });
  }
  await toolsGroupLeft(id, tab.windowId);
}

/// Where an agent's new tab goes in its window: right after the AutoCua group's last tab,
/// or first after the pinned tabs in a window with no group (the tab makes one there).
async function toolsGroupEnd(windowId) {
  const [tabs, [group]] = await Promise.all([
    chrome.tabs.query({ windowId }),
    chrome.tabGroups.query({ windowId, title: TOOLS_GROUP_TITLE }).catch(() => []),
  ]);
  const ends = group ? tabs.filter((t) => t.groupId === group.id).map((t) => t.index + 1) : [];
  return ends.length ? Math.max(...ends) : tabs.filter((t) => t.pinned).length;
}

/// The group back on the left of its window, first after the pinned tabs.
async function toolsGroupLeft(groupId, windowId) {
  const tabs = await chrome.tabs.query({ windowId });
  const first = Math.min(...tabs.filter((t) => t.groupId === groupId).map((t) => t.index));
  const pinned = tabs.filter((t) => t.pinned).length;
  if (Number.isFinite(first) && first !== pinned) await chrome.tabGroups.move(groupId, { index: pinned });
}

/// The guard: the person's new tabs stay on their side. Chrome's "+" (and Ctrl+T) puts a
/// new tab in the group of the tab on show, so with the agent's tab on show it joined the
/// AutoCua group. Such a tab (toolsPersonsNewTab) is taken out of the group at once and
/// goes to the end of the strip, right of the group. Only a tab made a moment ago
/// (TOOLS_FRESH_MS): one the person drags into the group later stays there.
const TOOLS_FRESH_MS = 3000;
const toolsFreshTabs = new Set();

/// A tab made a moment ago on the New Tab page, by no agent and by no page
/// (toolsOpenedBy).
function toolsPersonsNewTab(tab) {
  return toolsFreshTabs.has(tab.id) && toolsNewTabPage(tab.pendingUrl || tab.url) &&
    !toolsOurs.has(tab.id) && !toolsOpenedBy.has(tab.id);
}

async function toolsGuard(tab) {
  if (tab.groupId === chrome.tabGroups.TAB_GROUP_ID_NONE || !toolsPersonsNewTab(tab)) return;
  const group = await chrome.tabGroups.get(tab.groupId).catch(() => null);
  if (!group || group.title !== TOOLS_GROUP_TITLE) return;
  await toolsTabEdit(async () => {
    await chrome.tabs.ungroup(tab.id);
    await chrome.tabs.move(tab.id, { index: -1 });
  });
}

chrome.tabs.onCreated.addListener((tab) => {
  toolsFreshTabs.add(tab.id);
  setTimeout(() => toolsFreshTabs.delete(tab.id), TOOLS_FRESH_MS);
  toolsGuard(tab).catch(() => {});
});

chrome.tabs.onUpdated.addListener((tabId, change, tab) => {
  if (change.groupId !== undefined) toolsGuard(tab).catch(() => {});
});

/// The tab each agent works in now wears a lavender ring round its icon in the tab strip,
/// so the person can find it (owner, 2026-12-10). It moves with the agent (toolsNewTab,
/// toolsActivate, toolsReopen), goes back on every page loaded in that tab (the listener
/// below), and comes off when the run lets go. The ring is an icon drawn here round the
/// page's own (toolsRingIcon) and put in as the page's last <link rel=icon>, which Chrome
/// shows over the page's own (measured, Chrome 159). Web pages only, one tab at a time
/// (toolsRinging); decoration, never waited on by a tool and never failing one. Measured
/// limits: a page whose CSP allows no data: image keeps its own icon, and Chrome keeps the
/// ringed icon in the profile's history icons for every page the ring was on until that
/// page is visited again.
///
/// The ring blinks, a second on and a second off, in every ringed tab at once (owner,
/// 2026-12-10: "not fancy, just blink, less hardware intensive"). Chrome animates no tab
/// icon, so each beat swaps the ring link between the two icons drawn once per page icon:
/// `on` with the ring, `off` the same picture without it. One small call per ringed tab a
/// second, from a timer that runs only while a ring is on (toolsRingBlink); none to a
/// tab whose last swap has not come back (a frozen page) or that a popup holds, and none
/// to a tab where Chrome does not show the ring (a CSP that blocks it would be hit again
/// on every beat: measured, a violation event in the page each second).
const TOOLS_RING_COLOR = "#8f7bc9";
const TOOLS_RING_MARK = "ring";
const TOOLS_RING_FETCH_MS = 3000;
const TOOLS_RING_BLINK_MS = 1000;
const toolsRinged = new Map(); // line -> the tab it works in now
const toolsRingHrefs = new Map(); // tab -> {on, off}: the two icons its page was given
const toolsRingIcons = new Map(); // the page's icon -> its {on, off}, the last few
const toolsRingSwapping = new Set(); // tabs whose last beat has not come back
const toolsRingShown = new Set(); // tabs whose icon Chrome last said is the ring
let toolsRinging = Promise.resolve();
let toolsRingBlinker = null;
let toolsRingLit = true;

function toolsRingedTab(tabId) {
  for (const id of toolsRinged.values()) if (id === tabId) return true;
  return false;
}

function toolsRingOurs(tabId, url) {
  const icons = toolsRingHrefs.get(tabId);
  return !!icons && (url === icons.on || url === icons.off);
}

/// The agent on `line` works in this tab now: the ring goes on it and off the one before.
function toolsRing(line, tabId) {
  const was = toolsRinged.get(line);
  if (was === tabId) return;
  toolsRinged.set(line, tabId);
  if (was !== undefined) toolsRingQueue(was);
  toolsRingQueue(tabId);
  toolsRingBlink();
}

/// The run lets go (one agent, or every one when `last`): its rings come off.
function toolsUnring(line, last) {
  const tabs = [];
  for (const [l, id] of [...toolsRinged]) {
    if (l !== line && !last) continue;
    toolsRinged.delete(l);
    tabs.push(id);
  }
  toolsRingBlink();
  for (const id of tabs) toolsRingQueue(id);
  return toolsRinging;
}

/// The blink's timer: on while any ring is, gone with the last one.
function toolsRingBlink() {
  if (toolsRinged.size && toolsRingBlinker === null) {
    toolsRingLit = true;
    toolsRingBlinker = setInterval(toolsRingBeat, TOOLS_RING_BLINK_MS);
  } else if (!toolsRinged.size && toolsRingBlinker !== null) {
    clearInterval(toolsRingBlinker);
    toolsRingBlinker = null;
  }
}

function toolsRingBeat() {
  toolsRingLit = !toolsRingLit;
  for (const tabId of new Set(toolsRinged.values())) {
    const icons = toolsRingHrefs.get(tabId);
    if (!icons || !toolsRingShown.has(tabId) || toolsDialogs.has(tabId) || toolsRingSwapping.has(tabId)) continue;
    toolsRingSwapping.add(tabId);
    chrome.scripting.executeScript({
      target: { tabId }, func: toolsRingPage, injectImmediately: true,
      args: [TOOLS_RING_MARK, "blink", toolsRingLit ? icons.on : icons.off],
    }).catch(() => {}).finally(() => toolsRingSwapping.delete(tabId));
  }
}

/// Put the tab's ring as it should be now: on while an agent works in it, off otherwise.
function toolsRingQueue(tabId) {
  toolsRinging = toolsRinging.then(() => toolsRingNow(tabId)).catch(() => {});
}

async function toolsRingNow(tabId) {
  const tab = await chrome.tabs.get(tabId).catch(() => null);
  if (!tab || !/^https?:/i.test(tab.url || "")) return;
  const run = (mode, href) => chrome.scripting.executeScript({
    target: { tabId }, func: toolsRingPage, args: [TOOLS_RING_MARK, mode, href || ""], injectImmediately: true,
  }).then((r) => r && r[0] && r[0].result);
  if (!toolsRingedTab(tabId)) {
    if (toolsRingHrefs.delete(tabId)) await run("off");
    return;
  }
  const page = await run("read");
  if (!page) return;
  const icons = await toolsRingIcon(toolsRingSource(page.own, tab.url));
  if (!toolsRingedTab(tabId)) return; // moved on while the icon was drawn: the next call takes it off
  toolsRingHrefs.set(tabId, icons);
  if (!toolsRingOurs(tabId, page.ring) || !page.last) await run("on", toolsRingLit ? icons.on : icons.off);
}

/// The page's icon the ring goes round: its last one Chrome would take that is not an SVG
/// (the worker cannot draw one), else the site's /favicon.ico.
function toolsRingSource(own, url) {
  const raster = own.filter((l) => !/svg/i.test(l.type) && !/\.svg([?#]|$)/i.test(l.href));
  if (raster.length) return raster[raster.length - 1].href;
  try {
    return new URL("/favicon.ico", url).href;
  } catch (e) {
    return "";
  }
}

/// The ring round this icon, {on, off}: each an ICO of a 16 and a 32 pixel picture, `off`
/// the same picture without the ring. Chrome keeps the first icon it finds with both of
/// its sizes (favicon_handler.cc), so it keeps ours. An icon that does not load or cannot
/// be drawn gets the ring round a dot.
async function toolsRingIcon(src) {
  if (toolsRingIcons.has(src)) return toolsRingIcons.get(src);
  let pic = null;
  let keep = true;
  if (src) {
    try {
      const res = await fetch(src, { signal: AbortSignal.timeout(TOOLS_RING_FETCH_MS) });
      if (res.ok) pic = await createImageBitmap(await res.blob()).catch(() => null);
    } catch (e) {
      keep = false; // the network failed this time: asked again on the next page
    }
  }
  const on = [];
  const off = [];
  const png = async (canvas) => new Uint8Array(await (await canvas.convertToBlob({ type: "image/png" })).arrayBuffer());
  for (const size of [16, 32]) {
    const canvas = new OffscreenCanvas(size, size);
    const g = canvas.getContext("2d");
    const w = size / 8;
    const r = size / 2;
    g.fillStyle = g.strokeStyle = TOOLS_RING_COLOR;
    if (pic) {
      g.save();
      g.beginPath();
      g.arc(r, r, r - w, 0, 2 * Math.PI);
      g.clip();
      g.drawImage(pic, w, w, size - 2 * w, size - 2 * w);
      g.restore();
    } else {
      g.beginPath();
      g.arc(r, r, size * 0.1875, 0, 2 * Math.PI);
      g.fill();
    }
    off.push(await png(canvas));
    g.beginPath();
    g.arc(r, r, r - w / 2, 0, 2 * Math.PI);
    g.lineWidth = w;
    g.stroke();
    on.push(await png(canvas));
  }
  if (pic) pic.close();
  const icons = { on: toolsIco(on), off: toolsIco(off) };
  if (keep) toolsRingIcons.set(src, icons);
  if (toolsRingIcons.size > 32) toolsRingIcons.delete(toolsRingIcons.keys().next().value);
  return icons;
}

/// An ICO of these PNG pictures (16 then 32 pixels) as a data URL: its header, an entry
/// for each picture, then the pictures themselves.
function toolsIco(frames) {
  const head = 6 + 16 * frames.length;
  const ico = new Uint8Array(head + frames.reduce((n, f) => n + f.length, 0));
  const view = new DataView(ico.buffer);
  view.setUint16(2, 1, true);
  view.setUint16(4, frames.length, true);
  let at = head;
  frames.forEach((png, i) => {
    const entry = 6 + 16 * i;
    ico[entry] = ico[entry + 1] = 16 * (i + 1);
    view.setUint16(entry + 4, 1, true);
    view.setUint16(entry + 6, 32, true);
    view.setUint32(entry + 8, png.length, true);
    view.setUint32(entry + 12, at, true);
    ico.set(png, at);
    at += png.length;
  });
  let text = "";
  for (let k = 0; k < ico.length; k += 0x8000) text += String.fromCharCode.apply(null, ico.subarray(k, k + 0x8000));
  return `data:image/x-icon;base64,${btoa(text)}`;
}

/// In the page: "read" answers the page's own icons and the ring it has, "on" puts the
/// ring in as the last icon of <head>, "blink" swaps the icon of the ring already there,
/// "off" takes it out.
function toolsRingPage(mark, mode, href) {
  var head = document.head;
  if (!head) return null;
  // Chrome takes the icons among <head>'s own children, the last one first.
  var ring = null;
  var last = null;
  var own = [];
  for (var i = 0; i < head.children.length; i++) {
    var el = head.children[i];
    if (el.localName !== "link" || !/(^|\s)icon(\s|$)/i.test(el.rel)) continue;
    last = el;
    if (el.getAttribute("data-autocua") === mark) ring = el;
    else own.push({ href: el.href, type: el.type || "" });
  }
  if (mode === "read") return { own: own, ring: ring ? ring.href : null, last: !!ring && last === ring };
  if (mode === "blink") {
    if (ring) ring.href = href;
    return true;
  }
  if (mode === "on") {
    if (!ring) {
      ring = document.createElement("link");
      ring.rel = "icon";
      ring.setAttribute("sizes", "16x16 32x32");
      ring.setAttribute("data-autocua", mark);
    }
    ring.href = href;
    head.appendChild(ring);
    return true;
  }
  if (!ring) return true;
  ring.remove();
  // Chrome hears of an icon put in, not of one taken out: a copy of the page's own last
  // icon goes in and straight out again, so Chrome goes back to that icon.
  var back = document.createElement("link");
  back.rel = "icon";
  back.href = own.length ? own[own.length - 1].href : location.origin + "/favicon.ico";
  head.appendChild(back);
  back.remove();
  return true;
}

chrome.tabs.onUpdated.addListener((tabId, change) => {
  if (typeof change.favIconUrl === "string") {
    if (toolsRingOurs(tabId, change.favIconUrl)) toolsRingShown.add(tabId);
    else toolsRingShown.delete(tabId);
  }
  if (!toolsRingedTab(tabId)) return;
  // A page loaded in the agent's tab, or the page changed its icon over the ring (the
  // blink's own swaps come here too, every beat, and are let be).
  if (change.status === "complete" ||
      (typeof change.favIconUrl === "string" && !toolsRingOurs(tabId, change.favIconUrl))) {
    toolsRingQueue(tabId);
  }
});

/// Whether the person is at work in a tab of their own in this tab's window: the window
/// shows a tab outside the AutoCua group that no agent works in. The agent's tab is then
/// not brought over it (toolsActivate, background.js's scan): the agent works on in the
/// background, where the ring shows where it is. A window showing a tab of the group, or
/// one of the agent's, follows the agent as before (owner, 2026-12-10).
async function toolsPersonElsewhere(tab) {
  const [shown] = await chrome.tabs.query({ active: true, windowId: tab.windowId }).catch(() => []);
  if (!shown || shown.id === tab.id || toolsOurs.has(shown.id)) return false;
  // a new tab of the person's still in the group, on its way out (toolsGuard), is theirs
  if (shown.groupId === chrome.tabGroups.TAB_GROUP_ID_NONE || toolsPersonsNewTab(shown)) return true;
  const group = await chrome.tabGroups.get(shown.groupId).catch(() => null);
  return !group || group.title !== TOOLS_GROUP_TITLE;
}

/// Tabs a page opened (a link to a new tab, a popup), each with the tab of that page, for
/// toolsAgentTabs. Chrome's own openerTabId is not used there: a tab the person opens
/// with "+" can carry the tab on show, the agent's, as its opener.
const toolsOpenedBy = new Map();
chrome.webNavigation.onCreatedNavigationTarget.addListener((d) => {
  if (d.sourceTabId >= 0) toolsOpenedBy.set(d.tabId, d.sourceTabId);
});

/// The tabs an agent may see and act on: background.js's answer to browser.rs's `tabs`,
/// behind `<all_tabs>`, the tab a run starts in, switch_tab and close_tab. The agents'
/// own (toolsOurs), the tabs of an AutoCua group, and the tabs one of those opened (a
/// link to a new tab, a popup). A tab of the person's outside the group is not listed,
/// so no agent takes it over, switches to it or closes it, and a run with no tab of its
/// own opens one, which joins the group (owner, 2026-12-10). Nor is the person's new tab
/// in the group on its way out (toolsGuard).
async function toolsAgentTabs() {
  const [tabs, groups] = await Promise.all([
    chrome.tabs.query({}),
    chrome.tabGroups.query({ title: TOOLS_GROUP_TITLE }).catch(() => []),
  ]);
  const grouped = new Set(groups.map((g) => g.id));
  const mine = new Set(tabs.filter((t) => toolsOurs.has(t.id) ||
    (grouped.has(t.groupId) && !toolsPersonsNewTab(t))).map((t) => t.id));
  for (let more = true; more;) {
    more = false;
    for (const t of tabs) {
      if (!mine.has(t.id) && mine.has(toolsOpenedBy.get(t.id))) {
        mine.add(t.id);
        more = true;
      }
    }
  }
  return tabs.filter((t) => mine.has(t.id)).map((t) => (t.id === toolsGiven ? { ...t, given: true } : t));
}

/// The side panel's Include tab (sidepanel.js, background.js include_tab): the tab the
/// person has on show in the panel's window, one of theirs outside the AutoCua group,
/// goes into the group, so an agent may take it, and the next task starts in it (owner,
/// 2026-12-14: "user is working in now, want AI to continue on this one"). Only that tab
/// moves. A pinned tab is unpinned (a group takes none), a tab in a group of theirs
/// leaves it, and a new tab of theirs stays in (toolsGuard). It is the given tab
/// (toolsGiven) till an agent puts it on show (toolsActivate) or it closes:
/// toolsAgentTabs says so, and browser.rs start() drives it from a run's first step.
/// One at a time: the last one given. Its page waves as it goes in (toolsIncludeWave).
let toolsGiven = null;

async function toolsInclude(windowId) {
  const [tab] = await chrome.tabs.query({ active: true, windowId });
  if (!tab) throw new Error("no tab on show in this window");
  if (String(tab.url || tab.pendingUrl || "").startsWith(chrome.runtime.getURL(""))) {
    throw new Error("open a web page in this window first");
  }
  // its picture is taken meanwhile: the tab strip is not in it
  const shot = toolsIncludeShot(tab.id, windowId);
  toolsFreshTabs.delete(tab.id);
  await toolsTabEdit(async () => {
    const now = await chrome.tabs.get(tab.id);
    if (now.pinned) await chrome.tabs.update(tab.id, { pinned: false });
    if (now.groupId === chrome.tabGroups.TAB_GROUP_ID_NONE) return;
    const group = await chrome.tabGroups.get(now.groupId).catch(() => null);
    if (!group || group.title !== TOOLS_GROUP_TITLE) await chrome.tabs.ungroup(tab.id);
  });
  toolsGroup(tab.id);
  await toolsGrouping;
  const now = await chrome.tabs.get(tab.id);
  const group = now.groupId === chrome.tabGroups.TAB_GROUP_ID_NONE ? null
    : await chrome.tabGroups.get(now.groupId).catch(() => null);
  if (!group || group.title !== TOOLS_GROUP_TITLE) throw new Error("the tab could not go into the AutoCua group");
  toolsGiven = tab.id;
  shot.then((pic) => pic && toolsIncludeWave(tab.id, pic)).catch(() => {});
  return { id: tab.id };
}

/// The page given, as the person sees it, or null when there is no picture of it in time
/// (Chrome's own pages give none) or the tab is no longer on show. Chrome takes two such
/// pictures a second (measured: a third is refused for
/// MAX_CAPTURE_VISIBLE_TAB_CALLS_PER_SECOND), so one refused is asked again once, a
/// second later.
function toolsIncludeShot(tabId, windowId) {
  const take = async () => {
    if (!(await chrome.tabs.get(tabId)).active) return null;
    return chrome.tabs.captureVisibleTab(windowId, { format: "jpeg", quality: 92 });
  };
  return Promise.race([
    take().catch(() => toolsSleep(1000).then(take)).catch(() => null),
    toolsSleep(2500).then(() => null),
  ]);
}

/// The wave of the app's chat box (ui/chat_input/chat_input.tsx PairWave) over the page
/// given, up from its bottom right, by the panel's chat box (tab_wave.js, with the
/// library in wave_lib.js). Decoration: a page the extension may not script (Chrome's
/// own, the Web Store) has none.
async function toolsIncludeWave(tabId, pic) {
  const target = { tabId };
  await chrome.scripting.executeScript({ target, files: ["wave_lib.js", "tab_wave.js"], injectImmediately: true });
  await chrome.scripting.executeScript({ target, func: (p) => self.AutoCuaTabWave(p), args: [pic], injectImmediately: true });
}

/// browser.rs open_tab_impl(): a tab in the background, so the browser stays where the
/// person left it. The caller shows it (activate) and navigates it. In a browser with no
/// window, the tab is the one its new window comes with (toolsWindow).
async function toolsNewTab(url, line) {
  const win = await toolsWindow(url);
  const tab = win.tab || await chrome.tabs.create({
    url: url || "about:blank", active: false, windowId: win.id, index: await toolsGroupEnd(win.id),
  });
  toolsOurs.set(tab.id, line || null);
  toolsGroup(tab.id);
  toolsRing(line || null, tab.id);
  if (!toolsUnreachable(tab.url || tab.pendingUrl || url)) await toolsAttach(tab.id).catch(() => {});
  return { id: tab.id, windowId: tab.windowId, index: tab.index };
}

/// browser.rs show_tab(): put the tab on show in its window, without bringing the window
/// forward; the debugger goes on it now, so dialogs are heard from the start. Not while
/// the person works in a tab of their own there (toolsPersonElsewhere): the tab stays
/// behind and is the agent's all the same.
async function toolsActivate(tabId, waitLoad, line) {
  const was = await chrome.tabs.get(tabId);
  const tab = (await toolsPersonElsewhere(was)) ? was : await chrome.tabs.update(tabId, { active: true });
  toolsOurs.set(tabId, line || toolsOurs.get(tabId) || null);
  if (toolsGiven === tabId) toolsGiven = null; // taken (toolsInclude)
  toolsGroup(tabId);
  toolsRing(toolsOurs.get(tabId), tabId);
  if (!toolsUnreachable(tab.url || tab.pendingUrl)) await toolsAttach(tabId).catch(() => {});
  if (waitLoad && tab.status === "loading") await toolsWaitStatus(tabId);
  return { id: tab.id, url: tab.url, status: tab.status };
}

/// browser.rs close_target(): close one tab and say whether it left.
async function toolsCloseTab(tabId) {
  const all = await chrome.tabs.query({});
  if (all.length <= 1) throw new Error("cannot close the last tab - navigate it instead");
  // The debugger stays on through the close, so a "Leave site?" the page asks for is
  // answered Leave like any other (onEvent); the tab's state goes with it (onRemoved).
  // Chrome answers the removal only once the tab is gone, so it is not waited on past
  // the check below, which always replies.
  toolsClosing.add(tabId);
  try {
    chrome.tabs.remove(tabId).catch(() => {});
    for (let i = 0; i < 20; i++) {
      const gone = await chrome.tabs.get(tabId).then(() => false, () => true);
      if (gone) return { closed: true };
      await toolsSleep(100);
    }
    return { closed: false };
  } finally {
    toolsClosing.delete(tabId);
  }
}

/// browser.rs show_blank_page(): paint the logo into a tab that is really blank, over
/// Page.setDocumentContent, so the address bar stays about:blank.
async function toolsBlankPage(tabId, html) {
  // Chrome's New Tab page takes no extension: the tab goes to about:blank first, the same
  // empty surface for browser.rs, and the logo is painted there.
  const tab = await chrome.tabs.get(tabId);
  if (toolsNewTabPage(tab.url || tab.pendingUrl)) {
    const load = toolsNextLoad(tabId, 10000);
    await chrome.tabs.update(tabId, { url: "about:blank" });
    await load.promise;
  }
  const tree = await toolsCdp(tabId, "Page.getFrameTree");
  const frame = (tree && tree.frameTree && tree.frameTree.frame) || {};
  if (!frame.id) throw new Error("no frame to render into");
  const blank = /^(about:blank|chrome:\/\/newtab\/?|chrome:\/\/new-tab-page\/?|edge:\/\/newtab\/?)?$/.test((frame.url || "").trim());
  if (!frame.url || !blank) return { painted: false };
  await toolsCdp(tabId, "Page.setDocumentContent", { frameId: frame.id, html });
  return { painted: true };
}

// ============================================================ pages the extension may not script

/// Run `func(...args)` in the page: in the extension's world by chrome.scripting, or,
/// on a page the extension may not script (about:blank, the agent's logo page) but
/// the debugger can reach, by Runtime.evaluate in the page's own world. The overlay
/// on such a page is installed the same way (toolsGlow), so its entry points are
/// found where this looks.
async function toolsRunInPage(tabId, func, args, timeoutMs = TOOLS_RPC_MS) {
  if (toolsDialogs.has(tabId)) throw new Error(TOOLS_DIALOG_OPEN);
  try {
    // Now, in whatever document is there, like Runtime.evaluate: by default Chrome holds
    // an injection until the document is idle, which made the settle after a click that
    // loads a page wait for that page (measured: +1.2 s). Never into a page a popup holds.
    const ran = chrome.scripting.executeScript({ target: { tabId }, func, args, injectImmediately: true });
    const [r] = await toolsUnlessDialog(tabId, ran, () => { throw new Error(TOOLS_DIALOG_OPEN); });
    return r ? r.result : undefined;
  } catch (e) {
    if (!toolsScriptingRefused(e)) throw e;
  }
  const call = `(${func.toString()})(${args.map((a) => JSON.stringify(a === undefined ? null : a)).join(",")})`;
  const r = await toolsCdp(tabId, "Runtime.evaluate", { expression: call, awaitPromise: true, returnByValue: true }, timeoutMs);
  if (r && r.exceptionDetails) {
    const ex = r.exceptionDetails;
    throw new Error((ex.exception && ex.exception.description) || ex.text || "the page threw");
  }
  return r && r.result ? r.result.value : undefined;
}

/// A scan of one of Chrome's own pages, which no extension may read: the page as [1] and
/// a line saying so, so the agent can still go on to a web page (debug mode reads these).
function toolsChromePageScan(tab) {
  const url = tab.url || tab.pendingUrl || "";
  const w = tab.width || 0;
  const h = tab.height || 0;
  return {
    tree: "<element>\n  [1] <page scrollable>the whole page</page>\n" +
      `    ${url} is a Chrome page, which an extension cannot read or act on: go to a web page with update_tab or new_tab\n` +
      "</element>",
    summary: "1 interactive, 0 ms settle, 1 sessions, 0 frames skipped, 0 occluded, 0 noise",
    count: 1, sessions: 1, skipped: 0, occluded: 0, noise: 0, url, settled_ms: 0,
    hits: [[1, [0, 0, w, h]]], dpr: 1, screenshot: null, screenshot_plain: null,
    timings: { settle_ms: 0, scan_ms: 0, page_ms: 0, frames: 0, shot_ms: 0, total_ms: 0 },
  };
}

/// element.js elementScan() falls back on these for such a page: the page script run
/// through the debugger in the top frame, and Chrome's own screenshot of the tab.
const toolsScanFallback = {
  async read(tab, cfg, scan) {
    const value = await toolsRunInPage(tab.id, elementScanPage, [cfg, scan], 20000);
    return [{ frameId: 0, result: value }];
  },
  async capture(tab) {
    const r = await toolsCdp(tab.id, "Page.captureScreenshot", { format: "jpeg", quality: 75, captureBeyondViewport: false }, 10000);
    return `data:image/jpeg;base64,${r.data}`;
  },
  // For every page: the cursor's bubble off it while the picture is taken, then back.
  bubble(tabId, away) {
    return toolsRunInPage(tabId, toolsCursorCall, [away ? "bubble_away" : "bubble_back", null, null, ""]).catch(() => false);
  },
};

// ============================================================ the page after an action

/// controller/service.rs settle_after_action(), the page side: one animation frame, then
/// ACTION_QUIET_MS with no DOM mutation outside the overlay and no finite animation or
/// transition running, capped at ACTION_SETTLE_CAP_MS; answers "quiet 96ms" / "cap 600ms".
/// The ring's blink (its icon link, marked RING) is not the page changing.
function toolsSettlePage(QUIET, CAP, RING) {
  return new Promise(function (done) {
    var t0 = performance.now(), last = t0, timer = null, mo = null, over = false;
    var layer = document.querySelector('[data-AutoCua="overlay"]');
    function finish(why) {
      if (over) return;
      over = true;
      if (mo) mo.disconnect();
      clearTimeout(timer);
      done(why + " " + Math.round(performance.now() - t0) + "ms");
    }
    try {
      mo = new MutationObserver(function (records) {
        for (var i = 0; i < records.length; i++) {
          var r = records[i];
          if (layer && layer.contains(r.target)) continue;
          if (r.type === "attributes" && r.target.getAttribute && r.target.getAttribute("data-autocua") === RING) continue;
          last = performance.now();
          return;
        }
      });
      mo.observe(document.documentElement, { childList: true, subtree: true, attributes: true, characterData: true });
    } catch (e) {}
    function animating() {
      try {
        var all = document.getAnimations ? document.getAnimations() : [];
        for (var i = 0; i < all.length; i++) {
          var a = all[i];
          if (a.playState !== "running") continue;
          var target = a.effect && a.effect.target;
          if (target && layer && layer.contains(target)) continue;
          var timing = a.effect && a.effect.getTiming ? a.effect.getTiming() : null;
          if (timing && timing.iterations === Infinity) continue;
          return true;
        }
      } catch (e) {}
      return false;
    }
    function check() {
      var now = performance.now();
      if (now - t0 >= CAP) return finish("cap");
      if (animating()) { last = now; timer = setTimeout(check, 30); return; }
      if (now - last >= QUIET) return finish("quiet");
      timer = setTimeout(check, Math.max(10, QUIET - (now - last)));
    }
    requestAnimationFrame(function () { last = Math.max(last, performance.now()); check(); });
    setTimeout(function () { finish("cap"); }, CAP + 50);
  });
}

const TOOLS_ACTION_QUIET_MS = 80;
const TOOLS_ACTION_SETTLE_CAP_MS = 600;

async function toolsSettle(tabId, watch) {
  // Through the debugger, as controller/service.rs settle_after_action runs it over CDP:
  // a page that navigates away mid-wait ends the wait at once (its context is gone),
  // where a script injected into it was left waiting out the timer (measured: +1.3 s on
  // every click that loads a page). Any failure is "not settled", as there.
  let expression = `(${toolsSettlePage.toString()})(${TOOLS_ACTION_QUIET_MS}, ${TOOLS_ACTION_SETTLE_CAP_MS}, ${JSON.stringify(TOOLS_RING_MARK)})`;
  // The watchdog's look at the next action's element rides on the same call, the moment
  // the page is quiet (controller/view.rs follow): no call of its own.
  if (watch) expression += `.then(function (v) { var f = null; try { f = ${toolsWatchCall(watch.key, "follow", watch.ids)}; } catch (e) {} return [v, f]; })`;
  let value = null;
  try {
    const r = await toolsCdp(tabId, "Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true },
      TOOLS_ACTION_SETTLE_CAP_MS + 900);
    value = r && r.result ? r.result.value : null;
  } catch (e) {}
  const pair = watch && Array.isArray(value) ? value : [value, null];
  const settled = typeof pair[0] === "string" ? pair[0] : null;
  if (!watch) return { settled };
  return { settled, watch: { top: pair[1] || null, inner: await toolsFollowFrames(tabId, watch) } };
}

// ============================================================ the watchdog

/// controller/view.rs WATCH_PAGE, the same function (keep the two alike): the watchdog's
/// side in the page. It runs in the page's top frame, in the page's own world (through the
/// debugger, so the settle can read it too), and in another site's frame (executeScript).
///   "watch"  arg [[id, x, y], ...], points in this frame: notes the element a press there
///            hits, into open shadow roots and frames of the same site. Another site's
///            frame there is noted itself, and the point inside it handed back in `deeper`
///            ([place, [[id, x, y]], n]: n is its place in this run's own frame list).
///   "frame"  arg [[place, points], ...]: "watch" in the frame at that place only.
///   "follow" arg [id, ...]: how far each element this frame noted has moved since:
///            {id: [dx, dy]}, or {id: null} when it is gone or hidden.
/// A place is the frame's index in its parent's frames at each level ("1.0"), as
/// toolsFrameFocus counts them. Positions are in this frame's own viewport.
function toolsWatchPage(key, op, arg) {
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
}

/// toolsWatchPage as one expression for the debugger's Runtime.evaluate.
function toolsWatchCall(key, op, arg) {
  return `(${toolsWatchPage.toString()})(${JSON.stringify(String(key))}, ${JSON.stringify(op)}, ${JSON.stringify(arg)})`;
}

/// How long another site's frames get to answer the watchdog. A frame that never runs a
/// script holds the whole call (TOOLS_FRAMES_MS); the watchdog is to cost nothing, so it
/// waits far less and goes on without that frame.
const TOOLS_WATCH_FRAMES_MS = 300;

async function toolsWatchFrames(tabId, target, args) {
  const ran = chrome.scripting.executeScript({
    target: Object.assign({ tabId }, target), injectImmediately: true, func: toolsWatchPage, args,
  });
  const results = await Promise.race([ran.catch(() => null), toolsSleep(TOOLS_WATCH_FRAMES_MS).then(() => null)]);
  return results || [];
}

/// controller/view.rs watch(), the extension's way: the page's own run through the
/// debugger, then the frames of other sites the points fall in, one level at a time.
/// { found: [id, ...], frames: {id: [frameId, ...]} }, or null when the page could not say.
async function toolsWatch(tabId, key, points) {
  let top = null;
  try {
    const r = await toolsCdp(tabId, "Runtime.evaluate", { expression: toolsWatchCall(key, "watch", points), returnByValue: true }, 1000);
    top = r && r.result ? r.result.value : null;
  } catch (e) {}
  if (!top || !Array.isArray(top.found)) return null;
  const frames = {};
  let jobs = top.deeper || [];
  for (let level = 0; level < 4 && jobs.length; level++) {
    const byPlace = {};
    for (const [place, pts] of jobs) (byPlace[place] = byPlace[place] || []).push(...pts);
    const results = await toolsWatchFrames(tabId, { allFrames: true }, [String(key), "frame", Object.entries(byPlace)]);
    jobs = [];
    for (const r of results) {
      const v = r && r.result;
      if (!v || !Array.isArray(v.found)) continue;
      for (const id of v.found) (frames[id] = frames[id] || []).push(r.frameId);
      jobs.push(...(v.deeper || []));
    }
  }
  return { found: top.found, frames };
}

/// The watchdog's look inside the frames of other sites: what each frame named in
/// watch.frames answers for watch.ids ([{id: [dx, dy]}, ...]).
async function toolsFollowFrames(tabId, watch) {
  const frameIds = Array.isArray(watch.frames) ? watch.frames.filter((f) => typeof f === "number") : [];
  if (!frameIds.length) return [];
  const results = await toolsWatchFrames(tabId, { frameIds }, [String(watch.key), "follow", watch.ids]);
  return results.map((r) => r && r.result).filter(Boolean);
}

/// The watchdog's look with no settle to ride on (the action before it was a wait).
async function toolsFollow(tabId, watch) {
  let top = null;
  try {
    const r = await toolsCdp(tabId, "Runtime.evaluate", { expression: toolsWatchCall(watch.key, "follow", watch.ids), returnByValue: true }, 1000);
    top = r && r.result ? r.result.value || null : null;
  } catch (e) {}
  return { top, inner: await toolsFollowFrames(tabId, watch) };
}

// ============================================================ a tab that froze or crashed

/// How long one of the agent's tabs may go without answering a cheap request (the glow,
/// sent as each scan starts) before it counts as frozen (the owner's rule): it is then
/// closed and its page opened again in its place.
const TOOLS_FROZEN_MS = 5000;
/// How long a scan's read may run, once the page has started on it, before its tab is
/// asked whether it answers at all (toolsWatchScan). Long, like browser.rs's scan calls
/// (RPC_TIMEOUT): a question sent sooner waits behind a heavy page's own long read, and a
/// healthy page would look frozen. A page that never started on the read, or froze once
/// the read was back, is caught long before this (toolsWatchScan's ahead and back).
const TOOLS_SCAN_STUCK_MS = 30000;
/// How long a tab suspected of being frozen gets to answer a request with nothing to do
/// (toolsAnswers).
const TOOLS_PROBE_MS = 1000;
/// The agents' own tabs, each with the line (background.js) of the agent that drives it:
/// opened by it (new_tab), put on show by it (activate: its first tab and switch_tab), or
/// opened in place of one (toolsReopen). Only these are ever closed for freezing or
/// crashing; the person's tabs never are, even when the debugger went on one for some
/// other call. Several agents at once (a parallel run) each own their tabs here.
const toolsOurs = new Map();
/// Tabs of the person's whose glow was asked for and has not come back yet: a page that
/// stays frozen is asked once, not again on every step.
const toolsDressing = new Set();
/// Every glow request still out (toolsGlow), so letting go can wait for them before it
/// takes the glow off: one that landed after that put the glow back (measured).
const toolsDressings = new Set();
/// Tabs closed and opened again, or being: each is replaced once, however many
/// requests found it frozen.
const toolsReplaced = new Set();
/// tabId -> the reopen under way for it (toolsAwaitReopen).
const toolsReopens = new Map();
/// Pages opened again once already in this run, and the tabs opened for them: one that
/// freezes or crashes again gets a blank tab instead (as browser.rs recover_tab), even
/// when its page has moved to another address since. A tab the agent sends somewhere
/// else is a fresh start (toolsNavigate).
const toolsReopenedUrls = new Set();
const toolsReopenedTabs = new Set();
/// The lines letting go right now (toolsLetGo): nothing is opened again for an agent that
/// is gone.
const toolsLettingGo = new Set();
/// background.js: tells the agent side which tab took the place of one closed here, so
/// it drives the new one (bridge.rs reopened).
let toolsOnReopened = null;

/// Close a tab at once, the way debug mode's /json/close does: Target.closeTarget asks
/// no "Leave site?", which a frozen page could never answer (chrome.tabs.remove waits on
/// it for good while the debugger is on the tab, measured).
async function toolsForceClose(tabId) {
  const target = (await chrome.debugger.getTargets()).find((t) => t.tabId === tabId);
  if (target && toolsAttached.has(tabId)) {
    try {
      await chrome.debugger.sendCommand({ tabId }, "Target.closeTarget", { targetId: target.id });
      return;
    } catch (e) {
      // the tabs API below
    }
  }
  await chrome.tabs.remove(tabId);
}

/// What the model is told when a tab was closed and opened again (browser.rs
/// reopen_text says the same).
function toolsReopenText(why, url, reopened, again) {
  const page = url ? `the page on ${url}` : "the page";
  const what = why === "crashed" ? "crashed (its renderer died)" :
    `stopped answering for ${TOOLS_FROZEN_MS / 1000} s (it froze)`;
  if (reopened) {
    return `${page} ${what}, so its tab was closed and the same page opened again in a new tab in its ` +
      "place: anything typed into it and not submitted is gone, and so is its back and forward history";
  }
  return `${page} ${what}${again ? " again after it was opened again" : ""}, so its tab was closed and ` +
    "a blank tab opened in its place";
}

/// One of the agent's tabs froze or crashed: close it, open the same page in a new tab in
/// the same place (its back and forward history does not come back), tell the agent side
/// which tab took its place, and tell the model. Anything but a web page, and a page or
/// tab opened again once already, gets a blank tab instead. Never the person's tab, and
/// nothing once the agent is gone or the person took the browser back.
function toolsReopen(tabId, why) {
  if (!toolsOurs.has(tabId) || toolsReplaced.has(tabId) || toolsLettingGo.has(toolsOurs.get(tabId)) || toolsStoppedByPerson) {
    return Promise.resolve();
  }
  toolsReplaced.add(tabId);
  const work = (async () => {
    const tab = await chrome.tabs.get(tabId).catch(() => null);
    if (!tab || toolsLettingGo.has(toolsOurs.get(tabId))) return;
    const url = tab.url || tab.pendingUrl || "";
    const again = toolsReopenedUrls.has(url) || toolsReopenedTabs.has(tabId);
    const reopen = /^(https?|file):/i.test(url) && !again;
    if (reopen) toolsReopenedUrls.add(url);
    // The new tab first, right of the old one, which it then replaces: closing the
    // window's last tab first would close the window, and on Windows and Linux the last
    // window takes Chrome with it.
    const fresh = await chrome.tabs.create({
      url: reopen ? url : "about:blank", index: tab.index + 1, windowId: tab.windowId, active: tab.active,
    });
    toolsOurs.set(fresh.id, toolsOurs.get(tabId) || null);
    toolsGroup(fresh.id);
    for (const [l, id] of [...toolsRinged]) if (id === tabId) toolsRing(l, fresh.id);
    if (reopen) toolsReopenedTabs.add(fresh.id);
    // Told before the old tab goes, so the agent side knows where to look by the time a
    // call cut short by the close comes back.
    if (toolsOnReopened) toolsOnReopened(tabId, fresh.id);
    await toolsForceClose(tabId).catch(() => {});
    await toolsAttach(fresh.id).catch(() => {});
    toolsNotice(toolsReopenText(why, url, reopen, again), fresh.id);
  })().finally(() => toolsReopens.delete(tabId));
  toolsReopens.set(tabId, work);
  return work;
}

/// A call into one of the agent's tabs failed (a scan). When the tab crashed or froze
/// and is being opened again (Chrome can report the crash a moment after the call
/// failed), wait for that first, so the agent side hears which tab took its place before
/// it hears of the failure, and follows it rather than giving up.
async function toolsAwaitReopen(tabId, ms = 1000) {
  if (!toolsOurs.has(tabId) && !toolsReopens.has(tabId)) return;
  const until = Date.now() + ms;
  while (!toolsReopens.has(tabId) && !toolsReplaced.has(tabId) && Date.now() < until) await toolsSleep(50);
  const work = toolsReopens.get(tabId);
  if (work) await work.catch(() => {});
}

/// Whether a tab answers a request with nothing to do within `ms`. A page the extension
/// may not script is asked through the debugger; a tab that is gone, or a page that
/// refuses for any other reason, is not frozen.
async function toolsAnswers(tabId, ms = TOOLS_PROBE_MS) {
  const asked = chrome.scripting.executeScript({ target: { tabId }, func: () => 1, injectImmediately: true })
    .then(() => true, (e) => !toolsScriptingRefused(e) ||
      toolsCdp(tabId, "Runtime.evaluate", { expression: "1" }, ms).then(() => true, () => false));
  return Promise.race([asked, toolsSleep(ms).then(() => false)]);
}

/// Watch a scan of one of the agent's tabs for a page that froze under it, by the owner's
/// rule (silent for TOOLS_FROZEN_MS: frozen), at the two points where the scan hands the
/// page work. `ahead()`, called by element.js elementScan right before its read goes out,
/// sends a cheap question ahead of the read, as browser.rs rpc does ahead of each watched
/// call: the page answers it before it starts on the read, so the read's own length (a
/// heavy page) cannot hold the answer up, and a page that has not answered after
/// TOOLS_FROZEN_MS + TOOLS_PROBE_MS could not start on anything: it froze. `back()`,
/// called when the read is back and only the picture is still out, gives the picture
/// TOOLS_FROZEN_MS: a page that has not sent it by then, and does not answer a question
/// either (toolsAnswers), froze under the picture (a question asked the moment the read
/// was back caught nothing: measured, the page answered it and froze right after). Behind
/// both, a read still out after TOOLS_SCAN_STUCK_MS on a page that does not answer froze
/// inside the read (in a wait for one of its frames). A frozen page is opened again
/// (toolsReopen), which ends the scan. Nothing here is waited on, and a page held by a
/// popup is not frozen. Measured before this: a page that froze just after its glow was
/// answered held the scan for the whole 30 s, and one that froze under the picture 15 s.
function toolsWatchScan(tabId) {
  if (!toolsOurs.has(tabId)) return { ahead() {}, back() {}, stop() {} };
  let timer = null;
  let stopped = false;
  const arm = (ms) => {
    clearTimeout(timer);
    if (stopped) return;
    timer = setTimeout(async () => {
      if (toolsDialogs.has(tabId) || (await toolsAnswers(tabId))) return;
      if (!toolsDialogs.has(tabId)) toolsReopen(tabId, "froze").catch(() => {});
    }, ms);
  };
  arm(TOOLS_SCAN_STUCK_MS);
  return {
    // Once stopped (the scan answered), a read still running asks nothing and opens
    // nothing again.
    ahead() {
      if (stopped) return;
      toolsAnswers(tabId, TOOLS_FROZEN_MS + TOOLS_PROBE_MS).then((answered) => {
        if (!answered && !stopped && !toolsDialogs.has(tabId)) toolsReopen(tabId, "froze").catch(() => {});
      });
    },
    back: () => arm(TOOLS_FROZEN_MS),
    stop: () => {
      stopped = true;
      clearTimeout(timer);
    },
  };
}

// ============================================================ a scan reads a loaded page

/// How long one scan may spend waiting for its page and following the tab to new pages:
/// under the agent side's 40 s for the whole scan (browser.rs), so it answers in time.
const TOOLS_SCAN_BUDGET_MS = 30000;
/// How long a scan waits for one page to load before it reads what is there anyway.
const TOOLS_SCAN_LOAD_MS = 10000;
const TOOLS_PAGE_LEFT = Symbol("page left");
/// How long a scan may take in all before it answers with what it was still waiting for
/// (background.js), under the agent side's 40 s. The agent side then gets a named error
/// instead of "no answer from AutoCuaBridge in 40s" (measured before: a picture and a
/// frame that never came back), and the run still ends on it unless browser.rs takes one
/// more try. One read of a web page ends by about 30.2 s at worst: its load 11.1 s,
/// settle 3.06 s, then the longer of the frames' 10 s plus the page alone's 5 s, and the
/// picture's 4 s plus the debugger's 12 s. This deadline answers for what can run longer:
/// a page change during the read (a fresh load wait), the debugger's read after a late
/// "Cannot access" (up to 22 s more), chrome.debugger.attach itself (no limit of its
/// own), a tab in the background whose picture failed, which background.js puts on show
/// and reads again (0.3 s, then a second read of up to 30.2 s), and a read that ran out
/// of time, after which background.js asks for up to 5 s whether the page answers and
/// then opens it again, so the "reopened" notice can come after this answer.
const TOOLS_SCAN_DEADLINE_MS = 35000;
/// How the error of a scan that ran out of that time begins.
const TOOLS_SCAN_LATE = "scan ran out of time";

/// The owner's rule for a scan: read the page once it has loaded, never across a page
/// change. A tab with a new page on its way (a click that submitted a form) is waited
/// for, and a tab that moves on to a new page during the read is read again once that
/// page has loaded. The read of the page that went away is let go, not waited for:
/// Chrome keeps that page in its back/forward cache, frozen, and a frame of it caught
/// mid-read (a cross-site ad frame still waiting for its parent) never answers, so the
/// read never came back and the agent gave up after 40 s (measured: 4 of 8 such scans
/// hung, 0 of 12 with that cache off, 0 of 12 with no cross-site frames). A page that
/// stops answering is toolsWatchScan's (5 s, then opened again). `stage.at` is kept on
/// what the scan is waiting for, and once `stage.late` is set (background.js answered at
/// its deadline) no new read is started.
async function toolsScanLoaded(tabId, scan, stage = {}) {
  const until = Date.now() + TOOLS_SCAN_BUDGET_MS;
  for (;;) {
    if (stage.late) throw new Error("the scan was answered already");
    stage.at = "the page to load";
    await toolsPageLoaded(tabId, until);
    const left = toolsPageLeaves(tabId);
    // Asked inside the race below, so the page-change listeners come off even when the
    // tab is gone. A page that left while the tab was asked for is not read: that read
    // would start already let go, and set what the scan waits for.
    const read = chrome.tabs.get(tabId).then((tab) => (left.happened ? TOOLS_PAGE_LEFT : scan(tab)));
    let outcome;
    try {
      outcome = await Promise.race([read, left.promise]);
    } catch (e) {
      if (!left.happened) throw e;
      outcome = TOOLS_PAGE_LEFT; // the read failed because its page went away
    } finally {
      left.stop();
    }
    if (outcome !== TOOLS_PAGE_LEFT) return outcome;
    read.catch(() => {}); // it ends, if ever, only when that page comes back
    // That read stops at its next step (element.js elementScan).
    stage.turn = (stage.turn || 0) + 1;
    if (Date.now() >= until) throw new Error("scan failed: the page kept moving on to new pages");
  }
}

/// Until the tab has its page: none on its way (Chrome's pendingUrl) and the page's
/// document parsed (past readyState "loading"). After TOOLS_SCAN_LOAD_MS the scan reads
/// what is there; its settle waits out the rest of the loading.
async function toolsPageLoaded(tabId, until) {
  const stop = Math.min(until, Date.now() + TOOLS_SCAN_LOAD_MS);
  while (Date.now() < stop) {
    const tab = await chrome.tabs.get(tabId);
    if (!tab.pendingUrl && (await toolsDocumentParsed(tabId))) return;
    await toolsSleep(100);
  }
}

/// Whether the tab's page has parsed its document. A page that does not answer within
/// TOOLS_PROBE_MS, or one the extension may not script, counts as parsed: the scan has
/// its own ways with both (toolsWatchScan, the debugger read).
function toolsDocumentParsed(tabId) {
  const asked = chrome.scripting
    .executeScript({ target: { tabId }, injectImmediately: true, func: () => document.readyState })
    .then((r) => !(r && r[0] && r[0].result === "loading"), () => true);
  return Promise.race([asked, toolsSleep(TOOLS_PROBE_MS).then(() => true)]);
}

/// Resolves with TOOLS_PAGE_LEFT once a new page starts or commits in the tab: its own
/// main frame navigating, not a frame of the page loading something (an ad) and not the
/// page changing its own address (history.pushState).
function toolsPageLeaves(tabId) {
  const out = { happened: false };
  let seen = null;
  out.promise = new Promise((resolve) => {
    seen = (d) => {
      if (d.tabId !== tabId || d.frameId !== 0) return;
      out.happened = true;
      resolve(TOOLS_PAGE_LEFT);
    };
    chrome.webNavigation.onBeforeNavigate.addListener(seen);
    chrome.webNavigation.onCommitted.addListener(seen);
  });
  out.stop = () => {
    chrome.webNavigation.onBeforeNavigate.removeListener(seen);
    chrome.webNavigation.onCommitted.removeListener(seen);
  };
  return out;
}

// ============================================================ the glow and the cursor

/// The overlay's two files, staged beside this one by stage_bridge.rs: glow.css.js
/// defines AutoCua_CSS, glow.js adopts it and draws the edges and the cursor. They run
/// in the extension's own world, so the page never sees them.
const TOOLS_GLOW_FILES = ["glow.css.js", "glow.js"];
const TOOLS_GLOW_SCRIPT = "AutoCua-glow";
let toolsGlowRegistered = false;
let toolsGlowSource = null;

/// The overlay's source as one script, for a page the extension may not script but
/// the debugger can reach (the logo page): browser.rs glow_source, done here.
async function toolsGlowText() {
  if (toolsGlowSource === null) {
    const parts = [];
    for (const f of TOOLS_GLOW_FILES) parts.push(await (await fetch(chrome.runtime.getURL(f))).text());
    toolsGlowSource = parts.join("\n");
  }
  return toolsGlowSource;
}

/// Dress one open tab: as a content script, or through the debugger on a page the
/// extension may not script. False when neither way is open (Chrome's own pages).
async function toolsDress(tabId) {
  if (toolsDialogs.has(tabId)) return false; // frozen until answered; dressed on a later call
  try {
    const ran = chrome.scripting.executeScript({ target: { tabId }, files: TOOLS_GLOW_FILES, injectImmediately: true });
    await toolsUnlessDialog(tabId, ran, () => { throw new Error(TOOLS_DIALOG_OPEN); });
    return true;
  } catch (e) {
    if (toolsDialogs.has(tabId)) return false;
    if (!toolsScriptingRefused(e)) return false;
  }
  try {
    // Only into a document no content script reaches. The glow is not waited on, so this
    // can land after the tab has moved on to a web page, which has the content script's
    // overlay already: a second one in the page's own world was left behind by letting
    // go (measured).
    const expression = `if (!/^https?:$/.test(location.protocol)) {\n${await toolsGlowText()}\n}`;
    await toolsCdp(tabId, "Runtime.evaluate", { expression, returnByValue: true });
    return true;
  } catch (e) {
    return false;
  }
}

/// Pages a content script can run in; the rest (Chrome's pages, this extension's) are
/// skipped without a word, like browser.rs skips a tab it cannot arm.
function toolsScriptable(tab) {
  return !toolsUnreachable(tab.url || tab.pendingUrl || "");
}

/// browser.rs glow_tabs(): arm the overlay so every document from now on glows (a
/// registered document-start content script) and dress the pages already open: one tab,
/// or all of them. `only` (single-tab mode): this one tab and nothing else, as browser.rs
/// never decorates the tabs of parallel agents; no content script is registered then,
/// and the tab is dressed again on every call.
async function toolsGlow(tabId, only) {
  if (!only && !toolsGlowRegistered) {
    const have = await chrome.scripting.getRegisteredContentScripts({ ids: [TOOLS_GLOW_SCRIPT] }).catch(() => []);
    if (!have.length) {
      await chrome.scripting.registerContentScripts([{
        id: TOOLS_GLOW_SCRIPT, js: TOOLS_GLOW_FILES, matches: ["<all_urls>"], runAt: "document_start",
        allFrames: false, persistAcrossSessions: false,
      }]);
    }
    toolsGlowRegistered = true;
  }
  const tabs = typeof tabId === "number"
    ? [await chrome.tabs.get(tabId)]
    : await chrome.tabs.query({});
  // Nothing here is waited on, as browser.rs glow_tabs waits on nothing: one page that
  // did not answer held up every step (measured: the request ran out its whole time).
  // One of the agent's own tabs (toolsOurs) still silent after TOOLS_FROZEN_MS is
  // frozen, and is closed and opened again (toolsReopen). The person's own tabs are
  // never closed: a page showing an alert does not answer either, and Chrome does not
  // report an alert that opened before the debugger came (measured).
  let asked = 0;
  for (const t of tabs.filter(toolsScriptable)) {
    // Frozen or unloaded by Chrome itself to save power: not stuck, and it wakes when shown.
    if (t.frozen || t.discarded) continue;
    const ours = toolsOurs.has(t.id);
    // The person's own tab: asked one request at a time, so one that stays frozen does
    // not collect them.
    if (!ours && toolsDressing.has(t.id)) continue;
    if (!ours) toolsDressing.add(t.id);
    let answered = false;
    const dressing = toolsDress(t.id).finally(() => {
      answered = true;
      toolsDressings.delete(dressing);
      if (!ours) toolsDressing.delete(t.id);
    });
    toolsDressings.add(dressing);
    asked += 1;
    if (!ours) continue;
    // One of the agent's own tabs: asked every time, every request watched. Skipping a
    // tab whose last request was still out let a page that froze just after that one
    // was answered go unwatched (measured: the scan then ran out its 40 s).
    setTimeout(() => {
      if (!answered && !toolsDialogs.has(t.id)) toolsReopen(t.id, "froze").catch(() => {});
    }, TOOLS_FROZEN_MS);
  }
  return { asked };
}

async function toolsUnglow() {
  toolsGlowRegistered = false;
  await chrome.scripting.unregisterContentScripts({ ids: [TOOLS_GLOW_SCRIPT] }).catch(() => {});
}

/// How long letting go waits on one page to take its glow off: a frozen page keeps it
/// rather than hold up the rest.
const TOOLS_STRIP_MS = 1000;

/// How long the app's picture on a scraping step (the "frame" request) may take: it is
/// decoration, so a page that will not draw is given up on rather than waited for.
const TOOLS_FRAME_MS = 1500;

/// Take the glow off one open page (glow.js __AutoCuaGlowOff), the way it was put on:
/// as a content script, or through the debugger on a page the extension may not script.
async function toolsStripGlow(tabId) {
  if (toolsDialogs.has(tabId)) return; // frozen: the glow goes with its next document
  const off = () => { if (typeof window.__AutoCuaGlowOff === "function") window.__AutoCuaGlowOff(); };
  const run = chrome.scripting.executeScript({ target: { tabId }, func: off, injectImmediately: true })
    .catch((e) => {
      if (!toolsScriptingRefused(e) || !toolsAttached.has(tabId)) return;
      return chrome.debugger.sendCommand({ tabId }, "Runtime.evaluate", { expression: `(${off})()` }).catch(() => {});
    });
  await Promise.race([run, toolsSleep(TOOLS_STRIP_MS)]);
}

/// Let the browser go for one agent (`line`): on `release`, and from background.js when
/// the agent side goes away without one (Ctrl-C, killed, crashed: its socket closes in
/// every case). The last agent on the line (`last`) lets the whole browser go: no glow on
/// new pages, the glow taken off the open ones, then the debugger off every tab it is on,
/// so Chrome's bar goes and no dialog is answered for the person any more; tabs the
/// debugger is on that this worker does not know of (it restarted) go too. An agent among
/// others (a parallel run) lets only its own tabs go.
async function toolsLetGo(line, last = true) {
  toolsLettingGo.add(line);
  try {
    await toolsLetGoNow(line, last);
  } finally {
    for (const [id, l] of [...toolsOurs]) {
      if (l === line || last) toolsOurs.delete(id);
    }
    toolsLettingGo.delete(line);
  }
}

async function toolsLetGoNow(line, last) {
  if (last) await toolsUnglow();
  // A glow request still out would put the glow back once it is taken off.
  await Promise.race([Promise.allSettled([...toolsDressings]), toolsSleep(TOOLS_STRIP_MS)]);
  const mine = [...toolsOurs].filter(([, l]) => l === line).map(([id]) => id);
  const tabs = last
    ? (await chrome.tabs.query({}).catch(() => [])).filter(toolsScriptable).map((t) => t.id)
    : mine;
  await Promise.all([...tabs.map((id) => toolsStripGlow(id)),
    Promise.race([toolsUnring(line, last), toolsSleep(TOOLS_STRIP_MS)])]);
  if (last) {
    const targets = await chrome.debugger.getTargets().catch(() => []);
    const on = targets.filter((t) => t.attached && typeof t.tabId === "number").map((t) => t.tabId);
    for (const id of new Set([...toolsAttached, ...on])) await toolsDetach(id);
  } else {
    for (const id of mine) await toolsDetach(id);
  }
}

/// The front tab of a parallel run (agent_launcher.run_parallel_web_agents): this
/// extension's own agents.html (staged beside this file with the video it plays, from
/// AutoCua/logo), "Multiple agents running" over the looping background, with the number
/// of agents. The agents work in background tabs of their own and never take the front
/// from it; it is nobody's tab (not in toolsOurs), so no agent drives it. Reused when it
/// is open; a count under 2 closes it (the run is over).
async function toolsCover(count) {
  // Right after a launch the window can still be on its way ("No current window"): a
  // few more tries over 3 s before giving up.
  let last = null;
  for (let i = 0; i < 10; i++) {
    try {
      return await toolsCoverNow(count);
    } catch (e) {
      last = e;
      await toolsSleep(300);
    }
  }
  throw last;
}

async function toolsCoverNow(count) {
  const base = chrome.runtime.getURL("agents.html");
  await toolsWindowId(); // a window to work in, made if the browser has none
  const tabs = await chrome.tabs.query({});
  const open = tabs.filter((t) => (t.url || t.pendingUrl || "").startsWith(base));
  if (count < 2) {
    for (const t of open) {
      // The last tab of its window would take the window with it (and on Windows and
      // Linux the last window takes Chrome): that one goes back to an empty page instead.
      if (tabs.filter((o) => o.windowId === t.windowId).length <= 1) {
        await chrome.tabs.update(t.id, { url: "chrome://newtab/" })
          .catch(() => chrome.tabs.update(t.id, { url: "about:blank" }).catch(() => {}));
      } else {
        await chrome.tabs.remove(t.id).catch(() => {});
      }
    }
    return { shown: false };
  }
  const url = `${base}?n=${count}`;
  if (open.length) {
    await chrome.tabs.update(open[0].id, { url, active: true });
    for (const t of open.slice(1)) await chrome.tabs.remove(t.id).catch(() => {});
    return { shown: true, id: open[0].id };
  }
  // The empty tab the browser started on (about:blank, the New Tab page) takes the
  // cover, rather than an extra tab opening beside it (owner: "use the existing one").
  // Never an agent's own tab: a new one stays on about:blank (the logo page) until the
  // agent's first move, and computer use puts the cover up after its first browser
  // agent has started, so the cover took that agent's tab from it (measured).
  const blank = tabs.find((t) => !toolsOurs.has(t.id) &&
    (/^(about:blank)?$/.test(t.url || t.pendingUrl || "") || toolsNewTabPage(t.url || t.pendingUrl)));
  if (blank) {
    await chrome.tabs.update(blank.id, { url, active: true });
    return { shown: true, id: blank.id };
  }
  const windowId = await toolsWindowId();
  const tab = await chrome.tabs.create({ url, active: true, windowId });
  return { shown: true, id: tab.id };
}

/// The overlay's entry points, run in the extension's world of a page.
function toolsCursorCall(op, x, y, text) {
  const w = window;
  switch (op) {
    case "to": return !!(w.__AutoCuaCursor && w.__AutoCuaCursor(x, y));
    case "tap": return !!(w.__AutoCuaCursorTap && w.__AutoCuaCursorTap(x, y));
    case "down": w.__AutoCuaCursorDown && w.__AutoCuaCursorDown(); return true;
    case "up": w.__AutoCuaCursorUp && w.__AutoCuaCursorUp(); return true;
    case "place": w.__AutoCuaCursorPlace && w.__AutoCuaCursorPlace(x, y); return true;
    case "say": w.__AutoCuaSay && w.__AutoCuaSay(text); return true;
    case "bubble_away":
      // Answers once a frame without the bubble is drawn, or at once when there is no
      // bubble, or no frame to wait for (a tab in the background).
      if (!(w.__AutoCuaBubbleAway && w.__AutoCuaBubbleAway(true)) || document.hidden) return true;
      return new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => done(true))));
    case "bubble_back": w.__AutoCuaBubbleAway && w.__AutoCuaBubbleAway(false); return true;
    case "hide": w.__AutoCuaCursorHide && w.__AutoCuaCursorHide(); return true;
    case "scrape_on": w.__AutoCuaScrapeGlow && w.__AutoCuaScrapeGlow(true); return true;
    case "scrape_off": w.__AutoCuaScrapeGlow && w.__AutoCuaScrapeGlow(false); return true;
    case "scrape_feed": w.__AutoCuaScrapeFeed && w.__AutoCuaScrapeFeed(text); return true;
    default: return false;
  }
}

/// browser.rs cursor_to / cursor_press / cursor_sync / cursor_say / cursor_hide, and the
/// scraping-mode look (scrape_glow_on / _sync / _off) with the data its card streams
/// (scrape_feed, in `text`). `to` addresses the driven tab and answers whether the arrow
/// moved; the others reach every tab of this agent's (`line`) and wait for none of them,
/// since a click can navigate and a run can span tabs. Never the person's other tabs and
/// windows: the arrow is drawn only where the agent works (owner, 2026-12-10). The
/// scraping look comes addressed (`only`) to the one tab being read.
async function toolsCursor(msg, line) {
  const op = String(msg.op || "");
  const x = typeof msg.x === "number" ? Math.round(msg.x * 10) / 10 : null;
  const y = typeof msg.y === "number" ? Math.round(msg.y * 10) / 10 : null;
  const text = typeof msg.text === "string" ? msg.text : "";
  // `tap` (fast mode): the same, sent without waiting for the answer.
  if (op === "to" || op === "tap") {
    if (typeof msg.tabId !== "number") throw new Error(`cursor ${op}: no tab`);
    const moved = await toolsRunInPage(msg.tabId, toolsCursorCall, [op, x, y, text]).catch(() => false);
    return { moved: !!moved };
  }
  // single-tab mode: this agent's tab only (browser.rs reaches its own sessions only)
  const tabs = msg.only && typeof msg.tabId === "number"
    ? [await chrome.tabs.get(msg.tabId)]
    : (await chrome.tabs.query({})).filter((t) => toolsOurs.get(t.id) === line);
  for (const t of tabs.filter(toolsScriptable)) {
    toolsRunInPage(t.id, toolsCursorCall, [op, x, y, text]).catch(() => {});
  }
  return { sent: true };
}

// ============================================================ dispatch

/// The tab a tool request names; the Rust side always names one.
async function toolsTab(msg) {
  if (typeof msg.tabId === "number") return chrome.tabs.get(msg.tabId);
  const [tab] = await chrome.tabs.query({ active: true, lastFocusedWindow: true });
  if (!tab) throw new Error("no active tab");
  return tab;
}

function toolsRect(msg) {
  const r = msg.rect;
  if (!Array.isArray(r) || r.length !== 4 || r.some((v) => typeof v !== "number")) {
    throw new Error("the request needs rect: [x, y, w, h] in CSS px");
  }
  return r;
}

/// One tool request from the agent side, answered with its result; a failure throws
/// with the message the model should read.
async function toolsHandle(msg, line) {
  switch (msg.type) {
    case "click": {
      const tab = await toolsTab(msg);
      await toolsPress(tab.id, toolsRect(msg), Number(msg.hold_s) || 0, Number(msg.times) || 1);
      return { clicked: true };
    }
    case "input": {
      const tab = await toolsTab(msg);
      await toolsTypeInto(tab.id, toolsRect(msg), msg.text == null ? "" : String(msg.text), !!msg.enter);
      return { typed: true };
    }
    case "vault_input": {
      // controller/vault: input's typing with the vault's own focus test, and
      // `password` for the field test inside a frame. A type of its own, so a Chrome
      // still running an older copy of this file refuses it (unknown request) rather
      // than type with the looser test.
      const tab = await toolsTab(msg);
      await toolsTypeInto(tab.id, toolsRect(msg), String(msg.text), false, String(msg.focus), msg.password);
      return { typed: true };
    }
    case "keyboard": {
      const tab = await toolsTab(msg);
      const keys = toolsKeysOf(msg);
      await toolsChord(tab.id, keys);
      return { pressed: keys.map((k) => k.key) };
    }
    case "ground_click": {
      const tab = await toolsTab(msg);
      return toolsWriteAt(tab.id, msg);
    }
    case "ground_drag": {
      const tab = await toolsTab(msg);
      await toolsDrag(tab.id, toolsPoint(msg.from), toolsPoint(msg.to), msg.ms, !!msg.arrow);
      return { dragged: true };
    }
    case "scroll": {
      const tab = await toolsTab(msg);
      await toolsWheel(tab.id, toolsRect(msg), Number(msg.dx) || 0, Number(msg.dy) || 0);
      return { scrolled: true };
    }
    case "scroll_probe": {
      const tab = await toolsTab(msg);
      return { probe: await toolsScrollProbe(tab.id, toolsRect(msg)) };
    }
    case "run_script": {
      const tab = await toolsTab(msg);
      const code = msg.code == null ? "" : String(msg.code);
      if (!code.trim()) throw new Error("run_script needs JavaScript in `value`");
      return toolsEvaluate(tab.id, code);
    }
    case "navigate": {
      const tab = await toolsTab(msg);
      const url = String(msg.url || "");
      if (!url) throw new Error("navigate needs a url");
      await toolsNavigate(tab.id, url);
      return { loaded: true };
    }
    case "reload": {
      const tab = await toolsTab(msg);
      await toolsReload(tab.id);
      return { loaded: true };
    }
    case "history": {
      const tab = await toolsTab(msg);
      await toolsHistory(tab.id, Number(msg.delta) || 0);
      return { loaded: true };
    }
    case "wait_load": {
      const tab = await toolsTab(msg);
      // A wait sent on the line is capped at the default (the agent side gives up at 35 s).
      const sent = typeof msg.timeoutMs === "number" ? msg.timeoutMs : TOOLS_LOAD_MS;
      const ms = sent <= TOOLS_LOAD_MS ? sent : TOOLS_LOAD_MS;
      if (tab.status === "loading") await toolsWaitStatus(tab.id, ms);
      return { status: (await chrome.tabs.get(tab.id)).status };
    }
    case "new_tab":
      return toolsNewTab(msg.url ? String(msg.url) : "", line);
    case "activate": {
      const tab = await toolsTab(msg);
      return toolsActivate(tab.id, !!msg.wait_load, line);
    }
    case "close_tab": {
      const tab = await toolsTab(msg);
      return toolsCloseTab(tab.id);
    }
    case "dialog": {
      // controller/dialog: the model's answer to the popup holding this tab. Forgotten
      // BEFORE the answer goes: the page it frees may open the next one at once (a page
      // that reopens its alert), and that one must stay.
      const tab = await toolsTab(msg);
      if (!toolsDialogs.has(tab.id)) throw new Error("no popup is open on this tab");
      const answer = { accept: !!msg.accept };
      if (msg.accept && typeof msg.promptText === "string") answer.promptText = msg.promptText;
      toolsDialogGone(tab.id);
      await toolsCdp(tab.id, "Page.handleJavaScriptDialog", answer);
      return { answered: true };
    }
    case "blank_page": {
      const tab = await toolsTab(msg);
      return toolsBlankPage(tab.id, String(msg.html || ""));
    }
    case "settle": {
      const tab = await toolsTab(msg);
      const watch = msg.watch && Array.isArray(msg.watch.ids) ? msg.watch : null;
      return toolsSettle(tab.id, watch);
    }
    // The watchdog (controller/view.rs watch, follow): the tab is the one the Rust side
    // names, asked of nothing else, to cost nothing.
    case "watch":
      return { watch: await toolsWatch(typeof msg.tabId === "number" ? msg.tabId : (await toolsTab(msg)).id, msg.key, msg.points || []) };
    case "follow":
      return toolsFollow(typeof msg.tabId === "number" ? msg.tabId : (await toolsTab(msg)).id, msg);
    case "cursor":
      return toolsCursor(msg, line);
    case "frame": {
      // browser.rs scrape_frame: the page as it is, for the app's picture on a step of
      // scraping mode, when no scan runs. Photographed the way a scan photographs it
      // (element.js elementScan): Chrome's own capture of the tab on show, the debugger's
      // when that fails (a minimized window) or the tab is behind another. The app's
      // picture alone, so a page that will not draw costs the step TOOLS_FRAME_MS at
      // most. Not through a popup holding the page.
      const tab = await toolsTab(msg);
      if (toolsDialogs.has(tab.id)) return { frame: null };
      const take = async () => {
        const shown = tab.active
          ? await chrome.tabs.captureVisibleTab(tab.windowId, { format: "jpeg", quality: 75 }).catch(() => null)
          : null;
        return typeof shown === "string" ? shown : toolsScanFallback.capture(tab).catch(() => null);
      };
      const shot = await Promise.race([take(), toolsSleep(TOOLS_FRAME_MS).then(() => null)]);
      return { frame: typeof shot === "string" ? shot.slice(shot.indexOf(",") + 1) : null };
    }
    case "glow":
      return toolsGlow(typeof msg.tabId === "number" ? msg.tabId : null, !!msg.only);
    case "release": {
      const last = toolsLastLine(line);
      await toolsLetGo(line, last);
      if (last) toolsReset();
      return { released: true };
    }
    case "cover":
      return toolsCover(Number(msg.count) || 0);
    default:
      return undefined; // not a tool request
  }
}
