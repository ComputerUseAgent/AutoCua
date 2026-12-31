// The chat panel: Chrome's side panel, opened by the extension's icon in the toolbar
// (background.js). Chrome draws the panel's header (the name and the close button) itself.
// What is typed goes to the AutoCua app (background.js, over the app's line), which
// runs it as a Browser task. Meanwhile the box is locked as the app's is while its run
// goes, with the app's stop orb, and the round head of the app's terminal mode is under
// the message, with what the agent does in a box on its right (loading at first, then
// thinking, or the tool it called); at the end the agent's reply comes in on the left and the head goes, or the
// head goes and its question grows in that box, on the left; one with options is asked in
// a box that grows up out of the chat box instead, the chat box locked till it is answered
// (askUp). Under the text, the app's
// token meter. Each chat is saved in the app, and History brings one back. Scan shows
// the page as the extension's scanner reads it, in a view of its own over the chat; Scan
// again goes back to the chat.
const $ = (id) => document.getElementById(id);
const form = $("composer");
const text = $("text");
const messages = $("messages");
const hint = $("hint");
const scanBtn = $("scan");

// The box grows with the text, up to its CSS max-height; empty, it is one line.
// Measuring an empty box measured its placeholder, which wraps over many lines
// while Chrome's side panel is still opening (narrow), and kept the box tall.
const fit = () => {
  text.style.height = "";
  if (text.value) text.style.height = text.scrollHeight + "px";
};
text.addEventListener("input", fit);
window.addEventListener("resize", fit);
text.addEventListener("keydown", (e) => {
  if (e.key === "Enter" && !e.shiftKey) {
    e.preventDefault();
    form.requestSubmit();
  }
});

// The orbs, the desktop app's own (ui/chat_input): the grey send orb (send_button.html)
// and, while a task runs, the glowing stop orb (pc_button.html). Each says when it is
// clicked. Their frames take no clicks: .orb-hit, over them, presses the one that
// shows, as the app's does (chat_input.js), unless its page made it unclickable (on
// its way out). A frame is told what to show once its page is in: it listens from then.
const sendFrame = $("orb");
const stopFrame = $("stop-orb");
const loaded = (f) => new Promise((resolve) => {
  const d = f.contentDocument;
  if (d && d.readyState === "complete" && d.URL !== "about:blank") resolve();
  else f.addEventListener("load", () => resolve(), { once: true });
});
const frameIn = new Map([[sendFrame, loaded(sendFrame)], [stopFrame, loaded(stopFrame)]]);
const tell = (f, m) => frameIn.get(f).then(() => f.contentWindow.postMessage(m, "*"));
window.addEventListener("message", (e) => {
  if (e.source === sendFrame.contentWindow && e.data === "sendbtn:clicked") form.requestSubmit();
  else if (e.source === stopFrame.contentWindow && e.data === "pcbtn:clicked") stopRun();
});
// It takes no focus (kept, the box would get no keys at the task's end, and Space or
// Enter would press the orb again), and a double-click's second click is no second
// press (it would stop the task the first one sent).
$("orb-hit").addEventListener("mousedown", (e) => e.preventDefault());
$("orb-hit").addEventListener("click", (e) => {
  if (e.detail > 1) return;
  const frame = form.classList.contains("agent-active") ? stopFrame : sendFrame;
  const doc = frame.contentDocument;
  const orb = doc && doc.getElementById("stopAgentBtn");
  if (!orb || doc.defaultView.getComputedStyle(orb).pointerEvents === "none") return;
  orb.click();
});

// The panel's own AI provider and model, apart from the app's pick, kept in this
// page's storage. The lists come from the app (background.js {type: "models"}):
// every provider with its models, `ready` when its key is saved, Ollama's
// `online`, and the app's own pick, which the panel starts on. The last lists are
// kept as well, so the menus open at once from them; the app's answer, asked for
// as the panel opens (which also gets the line to the app up), refreshes them.
const stored = (k) => {
  try {
    return JSON.parse(localStorage.getItem(k) || "null");
  } catch (e) {
    return null;
  }
};
const lists = stored("models");
let providers = lists?.providers || [];
let pick = stored("pick") || (lists?.current?.provider ? lists.current : null); // {provider, model}
const save = () => localStorage.setItem("pick", JSON.stringify(pick));

// A message to the app through background.js, answered {ok, result} or {ok: false, error}.
const ask = (msg) => new Promise((resolve) => chrome.runtime.sendMessage(msg, (r) =>
  resolve(chrome.runtime.lastError ? { ok: false, error: chrome.runtime.lastError.message } : r || { ok: false, error: "no answer" })));

const label = () => {
  const p = providers.find((x) => x.id === pick?.provider);
  const m = p && p.models.find((x) => x.id === pick?.model);
  $("provider-name").textContent = p ? p.name : pick?.provider || "AI provider";
  $("model-name").textContent = m ? m.display_name : pick?.model || "Model";
  paintThink(false);
};

// Google's models are in pairs, one on its API key and one on Vertex ("gemini-4-carbon",
// "gemini-4-carbon-vertex"), each `ready` when its own is saved: the model `id`, or with
// `half` ("api", "vertex") its twin on that one, and the other of the two while only that
// one can run. Any other provider's model as it is.
const paired = (p, id, half) => {
  if (!id || !p?.models || !("vertex" in p)) return id;
  const api = id.replace(/-vertex$/, "");
  const twins = { api, vertex: `${api}-vertex` };
  return [twins[half] || id, twins.api, twins.vertex].find((x) => p.models.some((m) => m.id === x && m.ready)) || id;
};

// The app's lists; `changed` when they differ from the ones the panel had.
const loadModels = async () => {
  const r = await ask({ type: "models" });
  let changed = false;
  if (r.ok && r.result) {
    const fresh = r.result.providers || [];
    changed = JSON.stringify(fresh) !== JSON.stringify(providers);
    providers = fresh;
    localStorage.setItem("models", JSON.stringify(r.result));
    // Until a pick is made here, the panel follows the app's.
    if (!localStorage.getItem("pick") && r.result.current?.provider) pick = r.result.current;
    if (pick) {
      const p = providers.find((x) => x.id === pick.provider);
      pick = { ...pick, model: paired(p, pick.model) };
      // GitHub Copilot's list is what this account has: a model it has no more is no pick.
      if (p?.id === "copilot" && p.ready && !p.models.some((m) => m.id === pick.model)) pick.model = null;
    }
  }
  label();
  return { ...r, changed };
};

const line = (t) => Object.assign(document.createElement("div"), { className: "note", textContent: t });
// The bin of the app's Settings (ui/index.tsx TrashIcon).
const TRASH = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polyline points="3 6 5 6 21 6"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/></svg>';
const row = (text, { on, add, bin, dot, title } = {}) => {
  const b = Object.assign(document.createElement("button"), { type: "button", className: "item" + (on ? " on" : ""), title: title || "" });
  b.append(Object.assign(document.createElement("span"), { textContent: text }));
  if (dot) b.append(Object.assign(document.createElement("span"), { className: `dot ${dot}` }));
  if (add) b.append(Object.assign(document.createElement("span"), { className: "add", textContent: add }));
  if (bin) b.append(binOf("Delete the key"));
  return b;
};
const binOf = (title) => Object.assign(document.createElement("span"), { className: "bin", title, innerHTML: TRASH });

// Google's button in two halves (owner), where the others have Insert key or the bin: API,
// its key, and Vertex, its region and project ID on Google Cloud, each with a bin once it
// is saved. In its box (keyBox) they are the switch between the two: `at`, the one shown.
const halvesOf = (p, at) => {
  const two = make("span", "halves");
  for (const [half, name, saved] of [["api", "API", p.has_key], ["vertex", "Vertex", p.vertex]]) {
    const h = make(at ? "button" : "span", "half" + (half === at ? " on" : ""), { textContent: name });
    h.dataset.half = half;
    if (at) h.type = "button";
    else if (saved) h.append(binOf(half === "api" ? "Delete the key" : "Delete the region and project ID"));
    two.append(h);
  }
  return two;
};

// The ⋯ menu of a chat in History (openChatMenu), open or null.
let chatMenu = null;
const closeChatMenu = () => {
  if (chatMenu) chatMenu.remove();
  chatMenu = null;
};
const closeMenus = () => {
  $("provider-menu").hidden = true;
  $("model-menu").hidden = true;
  $("think-menu").hidden = true;
  $("history-menu").hidden = true;
  closeChatMenu();
};
// A menu opens at once on the lists the panel has (Loading only the first time,
// before any answer), and fills again if the app's answer changes them, unless a
// key is being typed in it.
const openMenu = (menu, fill) => {
  const wasOpen = !menu.hidden;
  closeMenus();
  if (wasOpen) return;
  if (providers.length) fill(menu);
  else menu.replaceChildren(line("Loading…"));
  menu.hidden = false;
  loadModels().then((r) => {
    if (menu.hidden || menu.querySelector(".edit")) return;
    if (!providers.length) menu.replaceChildren(line(`Not connected: ${r.error || "no providers"}`));
    else if (r.changed || !menu.querySelector(".item")) fill(menu);
  });
};

const choose = (p, half) => {
  pick = { provider: p.id, model: paired(p, pick?.provider === p.id ? pick.model : null, half) };
  save();
  label();
  closeMenus();
};

// Insert key: the row becomes a box for that provider's API key. Save (or Enter)
// hands it to the app, which writes it into its .env as its Settings' Save does;
// the provider is then ready, and picked. Google's box has its two halves on top, on
// `half`: the key, or the region and project ID, saved as the Settings' GCP Vertex does.
const keyBox = (b, p, half) => {
  const field = (props) => make("input", "", { type: "text", autocomplete: "off", spellcheck: false, ...props });
  const under = (name, ...parts) => { // a line of Google's box, its name on its left
    const l = make("label", "field");
    if (name) l.append(make("span", "", { textContent: name }));
    l.append(...parts);
    return l;
  };
  const box = make("div", "item edit" + (half ? " two" : ""));
  const name = make("span", "", { textContent: p.name });
  const key = field({ type: "password", placeholder: "Paste the API key" });
  const region = field({ value: p.vertex?.location || "global", placeholder: "global" });
  const project = field({ value: p.vertex?.project_id || "", placeholder: "my-gcp-project" });
  const go = make("button", "save", { type: "button", textContent: "Save" });
  const needed = () => (half === "vertex" ? project : key); // what Save waits for
  const ready = () => { go.disabled = !needed().value.trim(); };
  const draw = () => {
    if (!half) box.replaceChildren(name, key, go);
    else if (half === "api") box.replaceChildren(name, halvesOf(p, half), under("", key, go));
    else box.replaceChildren(name, halvesOf(p, half), under("Region", region), under("Project ID", project, go));
    ready();
    needed().focus();
  };
  b.replaceWith(box);
  draw();
  let err = null;
  let saving = false;
  box.addEventListener("input", ready);
  box.addEventListener("keydown", (e) => {
    if (e.key !== "Enter" || e.target.tagName !== "INPUT") return;
    e.preventDefault();
    if (!go.disabled) go.click();
  });
  box.addEventListener("click", (e) => {
    const h = e.target.closest(".half");
    if (!h || saving || h.dataset.half === half) return;
    half = h.dataset.half;
    if (err) err.remove();
    err = null;
    draw();
  });
  go.addEventListener("click", async () => {
    if (saving || !needed().value.trim()) return;
    saving = true;
    for (const x of [key, region, project, go]) x.disabled = true;
    const r = await ask({ type: "key", provider: p.id, ...(half === "vertex" ? { vertex: { location: region.value.trim(), project_id: project.value.trim() } } : { key: key.value.trim() }) });
    if (!r.ok) {
      saving = false;
      for (const x of [key, region, project, go]) x.disabled = false;
      needed().focus();
      if (!err) box.after((err = line("")));
      err.textContent = `Not saved: ${r.error}`;
      return;
    }
    key.value = "";
    await loadModels();
    choose(providers.find((x) => x.id === p.id) || p, half);
  });
};

// A line of text under a row of the menu.
const noteUnder = (b, text) => {
  let n = b.nextElementSibling;
  if (!n || !n.classList.contains("note")) b.after((n = line("")));
  n.textContent = text;
  n.scrollIntoView({ block: "nearest" });
};

// The bin: the app takes that provider's key out of its .env, as the bin in its
// Settings does, or, of Google's two halves, what `half` has saved. The menu stays open,
// the row with Insert key again.
const dropKey = async (b, p, half) => {
  b.disabled = true;
  const r = await ask({ type: "key", provider: p.id, delete: true, vertex: half === "vertex" ? {} : null });
  b.disabled = false;
  if (!r.ok) return noteUnder(b, `Not deleted: ${r.error}`);
  await loadModels();
  const menu = $("provider-menu");
  if (!menu.hidden && !menu.querySelector(".edit")) fillProviders(menu);
};

// Every provider: one with no key saved has Insert key, one with a key a bin; Google has
// its two halves. One with a `problem` (GitHub Copilot, not signed in) has Set up, which
// says what to do.
const fillProviders = (menu) => menu.replaceChildren(...providers.map((p) => {
  const two = "vertex" in p;
  const b = row(p.name, {
    on: p.id === pick?.provider,
    add: two || p.ready ? "" : p.problem ? "Set up" : "Insert key",
    bin: !two && !!p.has_key,
    dot: p.id === "ollama" ? (p.online ? "online" : "offline") : "",
    title: p.id === "ollama" ? (p.online ? "Ollama is online" : "Ollama is offline") : "",
  });
  if (two) b.append(halvesOf(p));
  b.addEventListener("click", (e) => {
    const half = e.target.closest(".half")?.dataset.half;
    if (e.target.closest(".bin")) dropKey(b, p, half);
    else if (half) keyBox(b, p, half);
    else if (p.ready) choose(p);
    else if (p.problem) noteUnder(b, p.problem);
    else keyBox(b, p, two ? "api" : undefined);
  });
  return b;
}));

// The picked provider's models.
const fillModels = (menu) => {
  const p = providers.find((x) => x.id === pick?.provider);
  if (!p) return menu.replaceChildren(line("Pick an AI provider first."));
  if (!p.models.length) return menu.replaceChildren(line(p.problem || "No models."));
  // Google's: those whose half is saved, while one is.
  const can = p.models.filter((m) => m.ready !== false);
  menu.replaceChildren(...(can.length ? can : p.models).map((m) => {
    const b = row(m.display_name, { on: m.id === pick.model });
    b.addEventListener("click", () => {
      pick = { provider: p.id, model: m.id };
      save();
      label();
      paintThink(true);
      closeMenus();
    });
    return b;
  }));
};

// Thinking, right of the Model button: the picked model's levels, lowest first, from the
// app's lists (llm_provider/thinking.json). It starts on the lowest level that thinks and
// goes back there when the model changes; every task takes it along, and the app runs any
// other model on its lowest. Gone for a model with no levels.
const THINK_LABELS = { off: "Off", on: "On", minimal: "Minimal", low: "Low", medium: "Medium", high: "High", xhigh: "Extra high", max: "Max" };
let think = null;
const levelsOf = () => {
  const p = providers.find((x) => x.id === pick?.provider);
  const m = p && p.models.find((x) => x.id === pick?.model);
  return m && Array.isArray(m.thinking) ? m.thinking : [];
};
// fresh: a model was just picked, so it starts on its lowest again.
function paintThink(fresh) {
  const levels = levelsOf();
  if (fresh || !levels.includes(think)) think = levels.find((l) => l !== "off") || levels[0] || null;
  $("think-pick").hidden = !levels.length;
  $("think-name").textContent = THINK_LABELS[think] || think || "Thinking";
}
const fillThink = (menu) => {
  const levels = levelsOf();
  if (!levels.length) return menu.replaceChildren(line("No thinking levels."));
  menu.replaceChildren(...levels.map((l) => {
    const b = row(THINK_LABELS[l] || l, { on: l === think });
    b.addEventListener("click", () => {
      think = l;
      paintThink(false);
      closeMenus();
    });
    return b;
  }));
};

// The strip above the chat box: the run's speed, Quality (the default) or Fast, with the
// picker of the desktop app's strip (ui/chat_input/strip_picker.js): the row that is on,
// with a caret; a click brings the strip up with both rows, the tick on the one that is
// on; a pick, a click elsewhere or Esc brings it down. Kept in this page's storage and
// sent with every task.
const strip = $("strip");
let speed = localStorage.getItem("speed") === "fast" ? "fast" : "quality";
const openStrip = (yes) => {
  strip.classList.toggle("open", yes);
  $("speed").setAttribute("aria-expanded", yes ? "true" : "false");
};
const paintSpeed = () => strip.querySelectorAll(".pick-option").forEach((row) => {
  const on = row.dataset.value === speed;
  row.classList.toggle("selected", on);
  row.setAttribute("aria-checked", on ? "true" : "false");
});
strip.querySelectorAll(".pick-option").forEach((row) => row.addEventListener("click", () => {
  if (!strip.classList.contains("open")) return openStrip(true); // the one row on show: up it comes
  speed = row.dataset.value;
  localStorage.setItem("speed", speed);
  paintSpeed();
  // its mark springs once, as in the app
  row.classList.remove("picked");
  void row.offsetWidth;
  row.classList.add("picked");
  setTimeout(() => row.classList.remove("picked"), 450);
  openStrip(false);
}));
paintSpeed();

// Include tab, on the right of the strip above the chat box (owner, 2026-12-14, 2026-12-16): the tab beside the panel,
// the one on show in its window, goes into the AutoCua group for the agent, and the next
// task starts in it (background.js include_tab, tools.js toolsInclude); its page waves
// as it goes in. On (green, Tab included, with a tick) while the tab on show is one of
// the group (tools.js TOOLS_GROUP_TITLE); off again for a tab that is not, a new one
// say, which a click includes in its turn. Still while a task runs (lockBox), as the
// Model button.
const includeBtn = $("include");
let panelWindow = null;
let including = false;
const paintInclude = async () => {
  if (panelWindow === null) return;
  const [tab] = await chrome.tabs.query({ active: true, windowId: panelWindow }).catch(() => []);
  const group = tab && tab.groupId !== chrome.tabGroups.TAB_GROUP_ID_NONE
    ? await chrome.tabGroups.get(tab.groupId).catch(() => null) : null;
  const done = !!group && group.title === "AutoCua";
  const mine = !tab || String(tab.url || tab.pendingUrl || "").startsWith(chrome.runtime.getURL(""));
  includeBtn.classList.toggle("done", done);
  includeBtn.disabled = done || mine || including;
  includeBtn.lastElementChild.textContent = done ? "Tab included" : "Include tab";
  fitInclude();
};
// Its icon alone (.tight) where its words do not fit: a narrow panel. Looked at again
// when the strip's row changes.
const fitInclude = () => {
  includeBtn.classList.remove("tight");
  const words = includeBtn.lastElementChild;
  if (words.scrollWidth > words.clientWidth + 0.5) includeBtn.classList.add("tight");
};
new ResizeObserver(fitInclude).observe(includeBtn.parentElement);
chrome.windows.getCurrent().then((w) => {
  panelWindow = w.id;
  paintInclude();
}, () => {});
chrome.tabs.onActivated.addListener(({ windowId }) => {
  if (windowId === panelWindow) paintInclude();
});
chrome.tabs.onUpdated.addListener((tabId, change, tab) => {
  if (tab.windowId === panelWindow && tab.active && ("groupId" in change || "url" in change)) paintInclude();
});
chrome.tabGroups.onUpdated.addListener((group) => {
  if (group.windowId === panelWindow) paintInclude();
});
includeBtn.addEventListener("click", async () => {
  if (includeBtn.disabled || panelWindow === null || form.classList.contains("agent-active")) return;
  including = true;
  includeBtn.disabled = true;
  const r = await ask({ type: "include_tab", windowId: panelWindow });
  including = false;
  await paintInclude();
  if (!r.ok) return note(`Include tab: ${r.error}`);
  // its tick springs once, as the picker's mark
  includeBtn.classList.remove("popped");
  void includeBtn.offsetWidth;
  includeBtn.classList.add("popped");
  setTimeout(() => includeBtn.classList.remove("popped"), 450);
});

$("provider").addEventListener("click", () => openMenu($("provider-menu"), fillProviders));
$("model").addEventListener("click", () => openMenu($("model-menu"), fillModels));
$("think").addEventListener("click", () => openMenu($("think-menu"), fillThink));
// A click outside the menus closes them. Inside is read from the click's own path:
// Insert key swaps the clicked row for the key box, so the row is gone by now.
document.addEventListener("click", (e) => {
  if (!e.composedPath().some((el) => el.classList && el.classList.contains("pick"))) closeMenus();
  if (!strip.contains(e.target)) openStrip(false);
});
document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape") return;
  closeMenus();
  openStrip(false);
});

// This chat's session in the app: the extension's own, never one of the app's chats
// (ui/service.py _run_extension_chat), saved in the app's chat store as the
// extension's, so History has it. The app names it with the answer to the first
// message; each later one sends it back, so the agent goes on with its memory and its
// tabs. New chat, or the panel opened again, starts a new one, unless the panel opens
// on a task still running: it goes on in that one's (adopt); a chat opened from History
// goes on in that one (openChat). `chatNo` counts the panel's chats, so what comes
// after a New chat stays out of the new one.
let session = null;
let chatNo = 0;

// The agent's round head, the app's terminal mode's own (tool_icons.js createMascot, 26 px
// as there; its eyes look around), with the tool box on its right: the chat's last line,
// on the left, only while a task runs (owner: not there by default). It comes with the
// task and goes at its end, and when the task asks you something. Calm: always grey, its
// eyes always slow (owner: no colour). The box (`box`) shows what the agent does now: an
// icon (tool_logo.js, `logo`) and a line (`say`; `last`, the line shown last), sliding in
// and shining. First, while the task starts, loading: the Waiting loader, with the next
// loading line every LINE_MS (`spin`), in the file's order from its first (`lineN`); then
// at each step, thinking: the breathing orb, a new thinking line every LINE_MS; and the
// tool it called, with one of that tool's lines at random. `state`: the one shown.
// `asking`: the box holds a question. New chat takes them away with the chat.
let sphere = null; // {row, head, box, logo, say, last, state, lineN, spin, asking}
const THINKING = "thinking";
const LOADING = "waiting"; // the file's key for its loading state
const make = (tag, className, props) => Object.assign(document.createElement(tag), { className, ...props });
const newHead = (s) => {
  const canvas = document.createElement("canvas");
  s.row.prepend(canvas);
  s.head = window.CliToolIcons.createMascot(canvas, 26, { calm: true });
};
const newBox = (s) => {
  const logo = make("span", "logo");
  const say = make("div", "say status-text");
  const box = make("div", "tool-box");
  box.append(make("div", "tool"));
  box.firstChild.append(logo, say);
  s.row.append(box);
  clearInterval(s.spin);
  Object.assign(s, { box, logo, say, state: null, lineN: 0, spin: null, asking: false });
};
const sphereLast = () => {
  if (!sphere) {
    sphere = { row: make("div", "sphere"), last: "" };
    newHead(sphere);
    newBox(sphere);
  }
  messages.append(sphere.row);
};
const dropHead = (s) => {
  if (s.head) s.head.dispose();
  s.head = null;
  s.row.querySelector(":scope > canvas")?.remove();
};
const dropSphere = () => {
  if (!sphere) return;
  dropHead(sphere);
  clearInterval(sphere.spin);
  sphere.row.remove();
  sphere = null;
};
// The task's end: the head and its box fade where they are, then their line goes, the
// chat closing up on its curve (glide).
const sphereOff = () => {
  const s = sphere;
  if (!s) return;
  sphere = null;
  clearInterval(s.spin);
  s.row.classList.add("leaving");
  setTimeout(() => {
    if (s.row.isConnected) glide(() => s.row.remove());
    dropHead(s);
  }, still() ? 0 : 200);
};

// What the box shows: an icon fades in over the last one, and a line slides in as the
// last slides out.
const ICON_FADE_MS = 240;
const iconTo = (s, name) => {
  const icon = s.logo.lastElementChild;
  if (icon) {
    icon.classList.add("out");
    setTimeout(() => icon.remove(), ICON_FADE_MS);
  }
  s.logo.append(window.ToolLogo.icon(name, 24));
};
const sayLine = (s, words) => {
  s.last = words;
  const old = s.say.lastElementChild;
  if (old) {
    window.ToolLogo.statusOut(old);
    setTimeout(() => old.remove(), window.ToolLogo.ENTER_MS);
  }
  s.say.append(window.ToolLogo.statusLine(words));
};
// A tool the agent called, with one of its lines (never the same line twice in a row), or
// one of the two states that last: loading, from the task's start till its first step,
// its lines in the file's order (as its StatusText shows them); and thinking, each step
// starting with it and coming back after the step's tools. A state's lines go on changing
// for as long as it lasts. A tool with no icon in tool_logo.js leaves the box as it is.
const lasts = (name) => name === LOADING || name === THINKING;
const nextLine = (s, name) => {
  if (name !== LOADING) return window.ToolLogo.line(name, s.last);
  const list = window.ToolLogo.LINES[LOADING];
  return list[s.lineN++ % list.length];
};
const showTool = (t) => {
  const s = sphere;
  if (!s || s.asking || !window.ToolLogo.has(t.name)) return;
  if (lasts(t.name) && s.state === t.name) return;
  s.state = t.name;
  s.lineN = 0;
  clearInterval(s.spin);
  s.spin = lasts(t.name) ? setInterval(() => sayLine(s, nextLine(s, t.name)), window.ToolLogo.LINE_MS) : null;
  iconTo(s, t.name);
  sayLine(s, nextLine(s, t.name));
  s.box.classList.add("on");
};

// What the app says the task did (its status's `tools`, numbered from the task's first:
// each tool it called, and `thinking` at each step's start), each shown in turn, a beat
// apart, as the app's chain plays a turn's tools; a tool, and the loading the task starts
// with, stays a while longer before the thinking comes over it (`held`: till its line has
// slid in and shone once). When
// more come than the beats keep up with, the oldest of those waiting go (four wait at
// most: a step's three tools and the next step's thinking).
const TOOL_GAP_MS = 500;
const TOOL_HOLD_MS = 1500;
const play = (mine) => {
  if (mine.toolTimer || !mine.toolQ.length || run !== mine || mine.no !== chatNo) return;
  const wait = mine.toolQ[0].name === THINKING ? mine.held - performance.now() : 0;
  if (wait <= 0) {
    const t = mine.toolQ.shift();
    showTool(t);
    mine.held = t.name === THINKING ? 0 : performance.now() + TOOL_HOLD_MS;
  }
  mine.toolTimer = setTimeout(() => {
    mine.toolTimer = null;
    play(mine);
  }, wait > 0 ? wait : TOOL_GAP_MS);
};
const feed = (mine, tools) => {
  if (!Array.isArray(tools)) return;
  for (const t of tools) {
    if (!t || typeof t.name !== "string" || !(t.n > mine.toolN)) continue;
    mine.toolN = t.n;
    mine.toolQ.push(t);
  }
  mine.toolQ.splice(0, mine.toolQ.length - 4);
  play(mine);
};

// Moves in the chat made smooth, by transform only: where each of its lines (and `also`)
// is on the screen is taken, the change made, and each one that moved slides from where it
// was to where it is now, on the curve and time of the app's ask box (container/ask/ask.tsx).
// A line inside another slides only by what it moved in it: the outer one's slide is on
// already when it is measured (`also` comes after the chat's lines).
const EASE = "cubic-bezier(0.25, 0.8, 0.25, 1)";
const SLIDE_MS = 340;
const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const glide = (change, also = []) => {
  const was = new Map([...messages.children, ...also].map((x) => [x, x.getBoundingClientRect()]));
  change();
  if (still()) return;
  // Only what is in sight on its way slides: in a long chat, a slide for each line out of
  // sight would cost a weak machine its frames.
  const view = messages.getBoundingClientRect();
  for (const [x, { left, top }] of was) {
    if (!x.isConnected) continue;
    const r = x.getBoundingClientRect();
    const dx = left - r.left;
    const dy = top - r.top;
    const seen = Math.min(top, r.top) < view.bottom && Math.max(top, r.top) + r.height > view.top;
    if (seen && (Math.abs(dx) >= 0.5 || Math.abs(dy) >= 0.5)) x.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: "none" }], { duration: SLIDE_MS, easing: EASE });
  }
};

// The box's bottom edge, from `from` (its height before the change) to its height now, by
// a white curtain under the edge with the box's own rounded bottom line on its top, moved
// by transform only: the box is laid out at its new height at once, and the curtain covers
// what is not shown yet. Shrinking, the box keeps its old height under the curtain till
// the end, and a margin as much the other way, so what is under it is already in its place;
// giving that height back can move the chat (at its end it scrolls less far), so that
// slides too. A curtain still going when the box changes again is done at once.
const CORNER = 12;
const reveal = (box, from) => {
  box.querySelector(":scope > .curtain")?.remove();
  const to = box.offsetHeight;
  if (from === to || still()) return;
  const c = make("div", "curtain");
  c.style.top = `${to - CORNER}px`;
  c.style.height = `${CORNER + Math.abs(to - from) + 1}px`;
  if (to < from) {
    box.style.minHeight = `${from}px`;
    box.style.marginBottom = `${to - from}px`;
  }
  box.append(c);
  const end = () => {
    if (!c.isConnected) return; // a later change took the box over
    c.remove();
    if (box.style.minHeight) glide(() => (box.style.minHeight = box.style.marginBottom = ""));
  };
  c.animate([{ transform: `translateY(${from - to}px)` }, { transform: "none" }], { duration: SLIDE_MS, easing: EASE }).finished.then(end, end);
};

// A change that makes the chat taller or shorter (its meta data, below), its lines sliding:
// a chat at its end stays there; `into`, opened by a click, comes into sight, its top first.
const moveChat = (change, also = [], into = null) => {
  const atEnd = endOf() - messages.scrollTop < 4;
  glide(() => {
    change();
    if (!into) {
      if (atEnd) messages.scrollTop = endOf();
      return;
    }
    const view = messages.getBoundingClientRect();
    const r = into.getBoundingClientRect();
    const under = r.bottom + 14 - view.bottom;
    if (under > 0) messages.scrollTop += Math.min(under, r.top - view.top - 14);
  }, also);
};

// The meta data (meta_data.js): what a turn's task wrote, its to-do, its notes and the data
// it scraped, in the turn, over its reply. While the task runs its box is over the head,
// from the first thing it writes (`wrote`: what the box shows, the app's `meta` at a look),
// and it stays there, also in a chat opened from History (metaOf).
const newMeta = (live) => window.MetaData.create({ live, move: moveChat, load: (id) => ask({ type: "status", scrape: id }) });
const metaIn = (mine, meta) => {
  const wrote = JSON.stringify(meta || null);
  if (!meta || wrote === mine.wrote) return;
  mine.wrote = wrote;
  if (mine.meta) return mine.meta.paint(meta);
  mine.meta = newMeta(true);
  mine.meta.paint(meta);
  moveChat(() => messages.insertBefore(mine.meta.box, sphere ? sphere.row : null));
};
const metaOf = (meta) => {
  if (!meta) return [];
  const m = newMeta(false);
  m.paint(meta);
  return [m.box];
};

// The chat scrolled to its end, or to the top of `x` when that would be out of sight.
const toEnd = (x) => {
  messages.scrollTop = endOf();
  const top = x.getBoundingClientRect().top - messages.getBoundingClientRect().top - 14;
  if (top < 0) messages.scrollTop += top;
};

// The task ended on a question (the app's status's `ask`: the question, and its options
// when it gave some, HTML the app made from the agent's Markdown, ui/markdown.py): the head
// goes, fading where it was, and its box takes the replies' line on the left, with the
// tool that asked in it saying it waits for your reply, shining, for as long as it waits
// (owner). With no options (ask_user) the question grows under them and the chat box
// opens for the answer (send). With options (user_choice) it is asked in a box that grows
// up out of the chat box (askUp), as in the app, and comes into this one with its answer
// (answer). At most three options show, as in the app.
const WAITING = "Waiting for your reply";
const askIn = ({ question, options: given }) => {
  sphereLast();
  const s = sphere;
  if (s.asking) return;
  const { box } = s;
  const from = box.offsetHeight;
  const canvas = s.row.querySelector(":scope > canvas");
  const head = s.head;
  s.head = null;
  const options = (Array.isArray(given) ? given : []).map(String).filter((o) => o.trim()).slice(0, 3);
  let q = null;
  if (!options.length) {
    q = make("div", "ask");
    q.append(make("div", "ask-question md", { innerHTML: String(question || "") }));
  }
  glide(() => {
    s.asking = true;
    s.state = null;
    clearInterval(s.spin);
    canvas?.classList.add("leaving");
    iconTo(s, options.length ? "user_choice" : "ask_user");
    sayLine(s, WAITING);
    s.spin = setInterval(() => {
      const line = s.say.lastElementChild;
      if (line) window.ToolLogo.shine(line);
    }, window.ToolLogo.LINE_MS);
    if (q) box.append(q);
    box.classList.add("on", "asking");
    toEnd(box);
  }, [box]);
  reveal(box, from);
  if (options.length) askUp(String(question || ""), options);
  setTimeout(() => {
    if (head) head.dispose();
    canvas?.remove();
  }, still() ? 0 : 200);
};

// The answer (send): under the question on the app's rounded L line (an option as the
// app's Markdown made it, what was written as it was written). A question asked in the
// strip's box comes into this one with it, as that box goes, quickly (askDown). The box
// stays where it is with the two, on the replies' line, the tool that asked and its line
// going (it waits no more), and the task goes on: the head comes back under them with a
// new box, loading first as at any task's start, as the app's ask box stays above its
// tool box and the run's bot.
const answer = (value, html) => {
  const s = sphere;
  const box = s.box;
  const from = box.offsetHeight;
  const a = html == null ? make("div", "ask-answer", { textContent: value }) : make("div", "ask-answer md", { innerHTML: html });
  let q = box.querySelector(".ask");
  const also = q ? [box, q] : [box];
  if (!q) {
    q = make("div", "ask");
    q.append(make("div", "ask-question md", { innerHTML: pop ? pop.question : "" }));
  }
  const tool = box.querySelector(".tool");
  askDown(true);
  glide(() => {
    clearInterval(s.spin);
    tool.classList.add("out");
    setTimeout(() => tool.remove(), 200);
    if (!q.isConnected) box.append(q);
    q.append(a);
    box.classList.replace("asking", "asked");
    messages.insertBefore(box, s.row);
    newHead(s);
    newBox(s);
    showTool({ name: LOADING });
    messages.scrollTop = endOf();
  }, also);
  reveal(box, from);
};

// A question with options, asked as the app asks it (ui/chat_input/popup/popup.tsx): a
// box that grows up out of the chat box, the strip's row folding away as it comes, with
// the question on top, the options under it (Recommended on the first), a 4th row to
// write your own answer in, ready to type in at once, and Submit under them (owner,
// 2026-12-14). A click picks a row, as do the keys 1 to 4 (Space on the row with the
// focus); Submit, or Enter, sends it (send): the box holds still till the app has it,
// then goes, quickly (askDown), and the question and the answer come into the chat
// (answer). Not sent, it stays up. Meanwhile the chat box is locked: its text read-only
// and no send orb. `pop`: the box while it is up, with the question for the chat.
const ASK_FAST = 120; // the box going: quick, as the app's (owner: fast, not a slide)
let pop = null;
const slideH = (el, from, to, ms, hold = false) => el.animate(
  [{ height: `${from}px`, opacity: from ? 1 : 0, overflow: "hidden" }, { height: `${to}px`, opacity: to ? 1 : 0, overflow: "hidden" }],
  { duration: still() ? 0 : ms, easing: EASE, fill: hold ? "forwards" : "none" });
const askUp = (question, options) => {
  askDown(false);
  const el = make("div", "ask-pop", { tabIndex: -1 });
  el.setAttribute("role", "group");
  el.setAttribute("aria-label", "The agent asks you");
  if (question.trim()) el.append(make("div", "ask-pop-q md", { innerHTML: question }));
  const list = make("div", "ask-pop-options");
  list.setAttribute("role", "radiogroup");
  list.setAttribute("aria-label", "Your answer");
  const own = options.length + 1;
  const input = make("textarea", "", { rows: 1, placeholder: "Your opinion" });
  input.setAttribute("aria-label", "Your opinion");
  const submit = make("button", "ask-pop-submit", { type: "button", textContent: "Submit", disabled: true });
  const rows = [...options, null].map((html, i) => {
    const r = make("div", "ask-option" + (html == null ? " own" : ""), { tabIndex: html == null ? -1 : 0 });
    r.setAttribute("role", "radio");
    r.setAttribute("aria-checked", "false");
    r.dataset.row = String(i + 1);
    r.append(make("span", "num", { textContent: String(i + 1) }));
    if (html == null) r.append(input);
    else r.append(make("span", "text md", { innerHTML: html }));
    if (i === 0 && html != null) r.append(make("span", "tag", { textContent: "Recommended" }));
    return r;
  });
  let picked = 0;
  const ready = () => picked > 0 && (picked !== own || input.value.trim() !== "");
  const choose = (n) => {
    picked = n;
    rows.forEach((r, i) => {
      r.classList.toggle("selected", i + 1 === n);
      r.setAttribute("aria-checked", i + 1 === n ? "true" : "false");
    });
    submit.disabled = !ready();
  };
  rows.forEach((r, i) => r.addEventListener("click", (e) => {
    if (e.target.closest("a")) return; // a link in an option opens its page, and picks nothing
    choose(i + 1);
    if (i + 1 === own) input.focus();
  }));
  // The own row grows with its lines, up to three (its CSS max-height), then scrolls.
  const grow = () => {
    input.style.height = "auto";
    input.style.height = `${input.scrollHeight}px`;
  };
  input.addEventListener("input", () => {
    grow();
    choose(own);
  });
  const go = () => {
    if (!ready() || run) return;
    if (picked === own) send(input.value.trim(), null, false);
    else send(rows[picked - 1].querySelector(".text").textContent.trim(), options[picked - 1]);
  };
  submit.addEventListener("click", go);
  // Enter sends; Alt or Shift+Enter in the own row is a new line there (put in here, so
  // every web engine does the same).
  el.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      if (!(e.altKey || e.shiftKey)) go();
      else if (e.target === input) {
        input.setRangeText("\n", input.selectionStart, input.selectionEnd, "end");
        grow();
        choose(own);
      }
      return;
    }
    if (e.target === input) return; // typing in the own row
    if (e.key === " " && e.target.dataset.row) {
      e.preventDefault();
      choose(Number(e.target.dataset.row));
      return;
    }
    const n = Number(e.key);
    if (n >= 1 && n <= own) {
      e.preventDefault();
      choose(n);
      if (n === own) input.focus();
    }
  });
  list.append(...rows);
  const foot = make("div", "ask-pop-foot");
  foot.append(submit);
  el.append(list, foot);
  // Up: the box opens while the row folds, both at once, so the strip grows in one move,
  // the chat keeping its end in view meanwhile (holdEnd), so the line that waits stays.
  const row = strip.querySelector(":scope > .pick-row");
  openStrip(false);
  const rowH = row.getBoundingClientRect().height;
  holdEnd();
  strip.prepend(el);
  strip.classList.add("asking");
  slideH(el, 0, el.getBoundingClientRect().height, SLIDE_MS);
  slideH(row, rowH, 0, SLIDE_MS);
  pop = { el, question };
  text.disabled = true;
  tell(sendFrame, "sendbtn:hide");
  input.focus({ preventScroll: true });
};
// The box goes: answered, quickly, its row coming back meanwhile; New chat or another
// chat, at once. The chat box opens again, unless the answer's task runs now.
const askDown = (animate) => {
  const p = pop;
  if (!p) return;
  pop = null;
  const row = strip.querySelector(":scope > .pick-row");
  strip.classList.remove("asking");
  if (!run) {
    text.disabled = false;
    tell(sendFrame, "sendbtn:show");
  }
  if (!animate || still()) return p.el.remove();
  holdEnd();
  p.el.classList.add("closing");
  slideH(row, 0, row.getBoundingClientRect().height, ASK_FAST);
  const end = () => p.el.remove();
  slideH(p.el, p.el.getBoundingClientRect().height, 0, ASK_FAST, true).finished.then(end, end);
};

// The chat: the messages sent on the right in the purple bubble, the agent's replies on
// the left, and the panel's own notes, each over the head. A new one scrolls into view
// from its top, so a long reply shows from its start.
const show = (el) => {
  messages.insertBefore(el, sphere ? sphere.row : null);
  messages.scrollTop = el.getBoundingClientRect().top - messages.getBoundingClientRect().top + messages.scrollTop - 14;
};
// How far the chat scrolls at most, from where its lines are laid out: a line sliding
// (glide, a transform) makes the chat taller for a moment, and the chat must never be
// held past its true end.
const endOf = () => {
  const last = messages.lastElementChild;
  if (!last) return 0;
  const bottom = last.offsetTop - messages.offsetTop - messages.clientTop + last.offsetHeight + parseFloat(getComputedStyle(messages).paddingBottom);
  return Math.max(0, bottom - messages.clientHeight);
};
// While the box changes size as a task starts or ends (its text taken out or put back),
// the chat keeps its end in view if it was there, so its last lines never go under the box.
let holdUntil = 0;
const holdEnd = () => {
  if (endOf() - messages.scrollTop < 4) holdUntil = performance.now() + 500;
};
new ResizeObserver(() => {
  if (performance.now() < holdUntil) messages.scrollTop = endOf();
}).observe(messages);
const bubble = (cls) => {
  hint.remove();
  const b = Object.assign(document.createElement("div"), { className: `msg ${cls}` });
  return b;
};
// A message sent: the head under it, and the chat down to it, as the terminal's.
const said = (t) => {
  const b = bubble("me");
  b.textContent = t;
  show(b);
  sphereLast();
  messages.scrollTop = messages.scrollHeight;
  return b;
};
// The agent's reply: its Markdown in HTML, rendered by the app as the app renders its
// own reply (ui/markdown.py, which escapes all else and lets only safe links through).
// Muted when the task ended short (an error, a stop, a step it could not finish), as
// the app's reply is then; a question it left waiting is not.
const replied = (outcome) => {
  const b = bubble("ai md" + (["success", "waiting"].includes(outcome.status) ? "" : " ended"));
  b.innerHTML = String(outcome.html || "");
  show(b);
};
const note = (t) => {
  messages.insertBefore(Object.assign(document.createElement("div"), { className: "note", textContent: t }), sphere ? sphere.row : null);
  messages.scrollTop = messages.scrollHeight;
};

// The panel's task while one runs: its session and number in the app (`sid`, `seq`,
// from the app's answer), the chat it was sent in (`no`; none for a task taken over
// already stopping, whose reply shows nowhere), whether Stop was pressed (`stopping`)
// and the app has it (`stopOk`), the looks at it that failed in a row (`fails`), what
// the box had in it when the panel took over a task already running or an option was
// clicked (`draft`), and its tools: the number of the last one the panel has (`toolN`),
// those waiting to show (`toolQ`), the beat between them (`toolTimer`) and till when the
// tool shown holds off the thinking (`held`). `sent`: the app was asked to run it (a
// message waits first while a task let go of is still ending, afterDying); `gone`: let go
// of (letGo); `ended`: the app never started it; `stopTries`: its Stop asked for again
// (sendStop). A message's bubble (`bubble`) and what the box gets back if it is taken
// back before it went (`back`, unsend). Its meta data's box (`meta`) and what it shows
// (`wrote`), metaIn.
let run = null;
const newRun = (fields) => ({ sid: null, seq: 0, no: chatNo, stopping: false, fails: 0, timer: null, draft: "", toolN: 0, toolQ: [], toolTimer: null, held: 0, sent: false, gone: false, ended: false, stopTries: 0, bubble: null, back: "", meta: null, wrote: "", ...fields });

// The box locked, as the app's when its run starts (chat_input.js beginRun): it keeps
// its size, the text is read-only, the Model button dims, the picker holds still, and the
// send orb goes and the stop orb comes (not for a task already stopping). A scan on show goes, back to the
// chat (Scan, which would take it away, is off now).
const lockBox = (stopOrb = true) => {
  closeMenus();
  openStrip(false);
  holdEnd();
  text.disabled = true;
  scanBtn.disabled = true;
  closeScan();
  form.classList.add("agent-active");
  strip.classList.add("active");
  tell(sendFrame, "sendbtn:hide");
  if (stopOrb) tell(stopFrame, "pcbtn:show");
  fit();
};

// And open again, as the app's when its run ends (restoreIdle, agentComplete): the stop
// orb of a task that ran pops away (gone already after a Stop; one that never started
// fades with its frame, as the app's) and the send orb comes back. The box takes the
// keys again, unless a menu's key box has them. A question waiting in the strip's box
// (askUp) keeps it locked, with no send orb, till it is answered.
const restoreIdle = (started = true) => {
  holdEnd();
  text.disabled = !!pop;
  scanBtn.disabled = scanBtn.classList.contains("scanning");
  form.classList.remove("agent-active");
  strip.classList.remove("active");
  if (started) tell(stopFrame, "pcbtn:vanish");
  if (!pop) tell(sendFrame, "sendbtn:show");
  fit();
  if (!pop && !document.activeElement?.closest(".menu")) text.focus();
};

// The task's end (`s`, the app's status, null when the app is gone): the box opens,
// with its reply on the left (after a Stop too, as the app's reply comes then), unless
// the chat is a new one now, and the head and its box go; a question stays in the box
// instead.
const finish = (mine, s) => {
  clearTimeout(mine.timer);
  clearTimeout(mine.toolTimer);
  run = null;
  const outcome = s && s.seq === mine.seq ? s.outcome : null;
  if (mine.no === chatNo) {
    gauge(outcome ? s.memory : null, false); // a compression's breathing ends, as the app's restoreIdle ends it
    if (outcome) metaIn(mine, s.meta);
    if (outcome?.status === "waiting") askIn(outcome.ask || { question: outcome.html });
    else {
      if (outcome) replied(outcome);
      sphereOff();
    }
  }
  restoreIdle();
  if (mine.draft && !text.value) {
    text.value = mine.draft;
    fit();
  }
};

// Stop, sent to the app till it has it (a Stop can go out before the app has said the
// task's session, and the line can fail). A task let go of (letGo) is asked again about
// once a second while the panel waits on it, as nothing else looks at it then.
const sendStop = (mine) => {
  if (mine.stopOk || mine.stopAsking || !mine.sid) return;
  mine.stopAsking = true;
  ask({ type: "stop", session_id: mine.sid }).then((r) => {
    mine.stopAsking = false;
    mine.stopOk = r.ok;
    if (!r.ok && mine.gone && dying === mine && ++mine.stopTries < DYING_MS / LOOK_MS) setTimeout(() => sendStop(mine), LOOK_MS);
  });
};

// A look at the task about once a second (the app's `status`), till it has ended. The
// box opens only then, also after a Stop: the app takes no next task before. Three
// looks with no answer in a row: the app is gone, and the box opens.
const LOOK_MS = 1000;
const look = async (mine) => {
  const r = await ask({ type: "status", session_id: mine.sid });
  if (run !== mine) return;
  const s = r.ok ? r.result || {} : null;
  if (!s) {
    if (++mine.fails < 3) mine.timer = setTimeout(() => look(mine), LOOK_MS);
    else finish(mine, null);
    return;
  }
  mine.fails = 0;
  if (s.running && s.seq === mine.seq) {
    feed(mine, s.tools);
    if (mine.no === chatNo) {
      gauge(s.memory, s.compressing);
      metaIn(mine, s.meta);
    }
    if (mine.stopping) sendStop(mine);
    mine.timer = setTimeout(() => look(mine), LOOK_MS);
    return;
  }
  finish(mine, s);
};

// Stop (the stop orb, as the app's): the task stops at once (a model call under way is
// let go, main_driver send_or_stop); its reply comes in once it has ended. A message
// still waiting for a task let go of to end was never sent: it is taken back (unsend).
const stopRun = (mine = run) => {
  if (!mine || mine.stopping) return;
  if (!mine.sent) return unsend(mine);
  mine.stopping = true;
  sendStop(mine);
};

// A message taken back before it went: the box opens with it back in it, its bubble and
// the head go, and a chat left empty shows its hint again. An answer's question stays up.
const unsend = (mine) => {
  run = null;
  mine.gone = true;
  clearTimeout(mine.timer);
  clearTimeout(mine.toolTimer);
  restoreIdle(false);
  if (mine.bubble) {
    mine.bubble.remove();
    sphereOff();
  }
  if (!messages.querySelector(":scope > .msg, :scope > .note, :scope > .tool-box")) messages.prepend(hint);
  if (!text.value) {
    text.value = mine.back;
    fit();
  }
};

// The token meter under the chat box (the desktop app's memory ring, memory_bar.js, here
// as it is): the size of the context the task's model calls sent, against the budget,
// and its arc breathing while a memory compression runs, as the app's status gives them
// (`memory`, `compressing`). The ring glides only when the size changes.
let metered = null;
const gauge = (memory, compressing) => {
  if (memory && (memory.used !== metered?.used || memory.cap !== metered?.cap)) {
    metered = { used: memory.used, cap: memory.cap };
    window.updateMemoryBar(memory.used, memory.cap);
  }
  if (compressing) window.memoryCompressionStart();
  else window.memoryCompressionEnd();
};

// New chat, or a chat opened from History, while a task runs: it is stopped and let go
// of at once (owner: "stop old right there, kill it"). It does nothing more (what a model
// call it was waiting on answers is thrown away), nothing of it shows, and the box opens.
// The app takes a next task only once it has ended, so a message sent before then waits
// for that (afterDying). One not sent yet goes nowhere.
let dying = null;
const letGo = () => {
  const mine = run;
  if (!mine) return;
  run = null;
  mine.gone = true;
  clearTimeout(mine.timer);
  clearTimeout(mine.toolTimer);
  if (mine.sent) {
    stopRun(mine);
    dying = mine;
  }
  restoreIdle();
};

// The task let go of, still ending: a message waits for it to have ended, looking about
// once a second (a model call it was waiting on can take a while), and asking it to stop
// again till the app has that. Not ended in DYING_MS, or the app gone, the message goes
// all the same, and the app says why it could not start.
const DYING_MS = 120000;
const afterDying = async (mine) => {
  const until = performance.now() + DYING_MS;
  let fails = 0;
  while (dying && run === mine && performance.now() < until) {
    const d = dying;
    if (d.ended) {
      dying = null;
      break;
    }
    if (d.sid) {
      sendStop(d);
      const r = await ask({ type: "status", session_id: d.sid });
      const s = r.ok ? r.result || {} : null;
      if (s) fails = 0; // only looks failing in a row end the wait
      if (s ? !(s.running && s.seq === d.seq) : ++fails >= 3) {
        if (dying === d) dying = null;
        break;
      }
    }
    await new Promise((go) => setTimeout(go, LOOK_MS));
  }
};

// The chat emptied, for a new one (New chat) or one from History (openChat): a task
// running is let go of, the head and a question waiting go, and the token meter empties
// and hides, as the app's New chat does to its ring. A scan on show goes, so the chat
// shows.
const clearChat = () => {
  letGo();
  askDown(false);
  closeScan();
  session = null;
  chatNo++;
  dropSphere();
  messages.replaceChildren(hint);
  metered = null;
  window.resetMemoryBar();
  window.hideMemoryBar();
  text.value = "";
  fit();
  text.focus();
};
$("new-chat").addEventListener("click", () => clearChat());

// Scan (the round button by the AI provider): the page beside the panel, read by the
// extension's own scanner as the agent reads it (background.js panelScan), shown in a view
// of its own over the chat, not in the chat (owner): how long the scan took and its parts,
// the summary line, where the app saved it (debug/iteration_N/), the picture with the
// marks and the element tree. Scan again takes it away, back to the chat, as New chat or a
// chat from History do. Off while a task runs (lockBox); a scan that ends after a New
// chat, or once a task has started, shows nowhere.
const scanView = $("scan-view");
const scanFrame = scanView.firstElementChild;
// What the view covers takes no clicks or keys meanwhile: typed into, the box would send.
const underScan = [messages, strip, form];
const showScan = (content) => {
  scanView.style.top = `${document.querySelector(".top").getBoundingClientRect().bottom}px`;
  scanFrame.replaceChildren(content);
  scanFrame.scrollTop = 0;
  underScan.forEach((el) => (el.inert = true));
  scanView.classList.add("open");
  scanBtn.setAttribute("aria-pressed", "true");
};
const closeScan = () => {
  if (!scanView.classList.contains("open")) return;
  scanView.classList.remove("open");
  underScan.forEach((el) => (el.inert = false));
  scanBtn.setAttribute("aria-pressed", "false");
  if (!text.disabled && !document.activeElement?.closest(".menu")) text.focus();
};
const scanCard = (reply) => {
  const r = reply.result || {};
  const t = r.timings || {};
  const ms = (v) => Math.round(Number(v) || 0);
  const frames = ms(t.frames);
  const time = make("div", "time", { textContent: String(ms(t.total_ms)) });
  time.append(make("small", "", { textContent: "ms" }));
  const split = make("div", "split");
  split.append(...[`settle ${ms(t.settle_ms)}`, `read ${ms(t.scan_ms)}`, `picture ${ms(t.shot_ms)}`, `${frames} frame${frames === 1 ? "" : "s"}`]
    .map((p) => make("span", "", { textContent: p })));
  const tree = String(r.tree || "");
  const card = make("div", "scan");
  card.append(
    make("div", "url", { textContent: String(r.url || ""), title: String(r.url || "") }),
    time,
    split,
    make("div", "summary", { textContent: String(r.summary || "") }),
    reply.saved ? make("div", "saved", { textContent: `Saved to ${reply.saved.dir}/` })
      : make("div", "saved bad", { textContent: `Not saved: ${reply.save_error || "unknown error"}` }));
  if (r.screenshot) card.append(make("img", "", { src: "data:image/jpeg;base64," + r.screenshot, alt: "" }));
  card.append(make("div", "tree-head", { textContent: `Tree (${tree.split("\n").length} lines)` }), make("pre", "", { textContent: tree }));
  return card;
};
scanBtn.addEventListener("click", async () => {
  if (scanView.classList.contains("open")) return closeScan();
  const no = chatNo;
  scanBtn.classList.add("scanning");
  scanBtn.disabled = true;
  const reply = await ask({ type: "scan" });
  scanBtn.classList.remove("scanning");
  scanBtn.disabled = form.classList.contains("agent-active");
  if (no !== chatNo || run) return;
  showScan(reply.ok ? scanCard(reply) : line(`Scan failed: ${reply.error}`));
});

// History: the extension's saved chats (the app's status with `history`, ui/service.py
// _ext_chats), the last used first, each its first message and when it was last used,
// dropping under the button as the provider's list does. The list shown last opens at
// once, the app's answer refreshing it. A click on one shows it again (openChat).
let chats = null;
const when = (at) => {
  if (!(Number(at) > 0)) return "";
  const d = new Date(Number(at) * 1000);
  const now = new Date();
  const time = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false });
  if (d.toDateString() === now.toDateString()) return time;
  const year = d.getFullYear() === now.getFullYear() ? {} : { year: "numeric" };
  return `${d.toLocaleDateString([], { day: "numeric", month: "short", ...year })}, ${time}`;
};
// A chat's ⋯: its menu, as each chat in the app's list has (ui/chat/chat.js
// openItemMenu), with Download conversation: the app writes the agent's memory of the
// chat to the Downloads folder as its own menu does (the status with `download`,
// ui/service.py _ext_download), and the item says it was saved, or why not.
const openChatMenu = (c, dots) => {
  closeChatMenu();
  const b = row("Download conversation");
  b.addEventListener("click", async () => {
    b.disabled = true;
    const r = await ask({ type: "status", session_id: c.id, download: true });
    b.firstChild.textContent = r.ok ? "Saved in Downloads" : `Not saved: ${r.error}`;
  });
  const at = dots.getBoundingClientRect();
  chatMenu = make("div", "menu chat-menu");
  chatMenu.style.top = `${at.bottom + 4}px`;
  chatMenu.style.right = `${Math.max(8, innerWidth - at.right)}px`;
  chatMenu.append(b);
  $("history-menu").after(chatMenu);
};
const fillHistory = (menu) => {
  if (!chats.length) return menu.replaceChildren(line("No chats yet."));
  menu.replaceChildren(...chats.map((c) => {
    const b = make("button", "item chat" + (c.id === session ? " on" : ""), { type: "button", title: String(c.title) });
    b.append(make("span", "title", { textContent: String(c.title) }), make("span", "when", { textContent: when(c.at) }),
      make("span", "more", { title: "Chat options", textContent: "⋯" }));
    b.addEventListener("click", (e) => {
      const dots = e.target.closest(".more");
      if (dots) openChatMenu(c, dots);
      else openChat(c.id);
    });
    return b;
  }));
};
$("history").addEventListener("click", () => {
  const menu = $("history-menu");
  const wasOpen = !menu.hidden;
  closeMenus();
  if (wasOpen) return;
  if (chats) fillHistory(menu);
  else menu.replaceChildren(line("Loading…"));
  menu.hidden = false;
  ask({ type: "status", history: true }).then((r) => {
    if (menu.hidden) return;
    if (r.ok && Array.isArray(r.result?.chats)) {
      chats = r.result.chats;
      fillHistory(menu);
    } else if (!chats) menu.replaceChildren(line(`Not connected: ${r.error || "no answer"}`));
  });
});

// A chat's saved turns (_ext_open), as the chat showed them: each message sent in it on
// the right, what its task wrote (metaOf) and the reply it got on the left, as at that
// task's end. Its task running now has no reply yet, and so has its last one when the
// question it ended on is asked again (`asking`, showChat).
const turnsOf = (turns, asking = false) => (Array.isArray(turns) ? turns : []).flatMap((t, i, all) => [
  make("div", "msg me", { textContent: String(t.task) }),
  ...metaOf(t.meta),
  ...(t.status === "running" || (asking && i === all.length - 1) ? []
    : [make("div", "msg ai md" + (["success", "waiting"].includes(t.status) ? "" : " ended"), { innerHTML: String(t.html || "") })]),
]);

// A chat from History, shown again (the app's status with `open`, ui/service.py
// _ext_open): its turns, and the token meter as it was left. The next message goes on in
// it, with the agent's memory and its tabs; one sent before its turns are in goes on in
// it too, and they come above it. A task running is let go of first, as on New chat; the
// chat open now stays as it is.
const openChat = async (id) => {
  closeMenus();
  closeScan();
  if (id === session) return;
  clearChat();
  session = id;
  const no = chatNo;
  const r = await ask({ type: "status", session_id: id, open: true });
  if (no !== chatNo) return;
  const c = r.ok ? r.result?.chat : null;
  if (!c) {
    if (!run) session = null;
    hint.remove();
    note(`Not opened: ${r.ok ? "the chat is gone" : r.error}`);
    return;
  }
  showChat(c);
};
// A chat opened (`c`, _ext_open) in the panel's chat. Its last task ended on a question
// still waiting (its turn's `ask`): asked again in the box beside the head, as at that
// task's end (askIn), the next message its answer; unless a message sent already goes on
// in the chat (`run`): then it shows as the reply it was.
const showChat = (c) => {
  const turns = Array.isArray(c.turns) ? c.turns : [];
  const left = !run && turns.length ? turns[turns.length - 1].ask || null : null;
  const lines = turnsOf(turns, !!left);
  if (lines.length) {
    hint.remove();
    messages.prepend(...lines);
  }
  if (left) askIn(left);
  messages.scrollTop = endOf();
  if (run) return; // the meter is that message's task's
  gauge(c.memory, false);
  window.showMemoryBar();
};

// A message sent: what is typed in the box (`typed`), or the answer given in the strip's
// box to the question the last task ended on (askUp): an option (`html`, the option as the
// app made it) or what was written in its own row; what the box had then is kept for
// after. While that question is up, the message is its answer, which goes under it
// (answer) instead of into a bubble, once the app has it: not sent, the question stays
// up, and the box gets back what it had. The token meter shows from the chat's first
// message, as the app's does. A task let go of still ending, the message waits for it
// (afterDying), the box locked as for a task.
const send = (value, html, typed = html == null) => {
  if (run) return; // the box is locked while a task runs
  const chosen = providers.find((x) => x.id === pick?.provider);
  if (chosen && !chosen.ready) {
    note(chosen.problem || `Insert the ${chosen.name} key first.`);
    if (chosen.problem) loadModels(); // it may be fine by now: then the next Send goes out
    return;
  }
  if (pick?.provider && !pick.model) {
    note("Pick a model first.");
    return;
  }
  const draft = typed ? "" : text.value;
  const answering = !!sphere?.asking;
  let bubble = null;
  if (!answering) {
    bubble = said(value);
    showTool({ name: LOADING });
  }
  text.value = "";
  window.showMemoryBar();
  const mine = (run = newRun({ draft, bubble, back: typed ? value : draft, held: answering ? 0 : performance.now() + TOOL_HOLD_MS }));
  const msg = { type: "chat", text: value, provider: pick?.provider || null, model: pick?.model || null, speed,
    thinking: levelsOf().includes(think) ? think : null };
  lockBox();
  afterDying(mine).then(() => {
    if (run !== mine) return null; // let go of before it went: never sent
    mine.sent = true;
    return ask({ ...msg, session_id: session });
  }).then((r) => {
    if (!r) return;
    if (run !== mine) {
      // Let go of while the app started it: stopped once its session is known (letGo).
      if (r.ok && typeof r.result?.session_id === "string") {
        mine.sid = r.result.session_id;
        mine.seq = r.result.seq;
        sendStop(mine);
      } else mine.ended = true;
      return;
    }
    if (!r.ok || typeof r.result?.session_id !== "string") {
      // Not started: the box opens with the message back in it, as the app's does, and
      // the head goes (no task runs).
      run = null;
      restoreIdle(false);
      if (mine.no === chatNo) {
        text.value = typed ? value : draft;
        fit();
        note(`Not sent: ${r.ok ? "no answer from the app" : r.error}`);
        if (!answering) sphereOff();
      }
      return;
    }
    if (answering && mine.no === chatNo && sphere?.asking) {
      answer(value, html);
      mine.held = performance.now() + TOOL_HOLD_MS;
    }
    mine.sid = r.result.session_id;
    mine.seq = r.result.seq;
    if (mine.no === chatNo) session = mine.sid;
    if (mine.stopping) sendStop(mine);
    mine.timer = setTimeout(() => look(mine), LOOK_MS);
  });
};
form.addEventListener("submit", (e) => {
  e.preventDefault();
  if (pop) return; // locked: the question in the strip is answered there
  const value = text.value.trim();
  if (value) send(value);
});

// The panel opened while the extension's task runs (sent from this panel before it was
// closed, or from another window's): it shows that task locked, as the app's window
// shows a run it did not start (chat_input.js remoteRunStarted), with the chat's turns
// before it, can stop it, and goes on in its session.
const adopt = async () => {
  const no = chatNo;
  const r = await ask({ type: "status" });
  const s = r.ok && r.result;
  if (s && !s.running) return reopenAsking(no);
  if (!s || !s.running || typeof s.session_id !== "string") return;
  // Already stopping (its Stop, or a New chat, came before the panel was opened again),
  // or a New chat here (or a chat from History) before the app answered: let go of, as
  // on New chat. Nothing of it shows and its session is not taken up; the box stays open,
  // and a message sent before it has ended waits for that (afterDying).
  if (s.stopping || no !== chatNo) {
    // (a task let go of here already is this one, or one over: one task runs at a time)
    if (!dying || dying.seq !== s.seq) {
      dying = newRun({ sid: s.session_id, seq: s.seq, no: null, sent: true, gone: true, stopping: !!s.stopping, stopOk: !!s.stopping });
      stopRun(dying);
    }
    return;
  }
  if (run || session) return;
  if (s.task) said(String(s.task));
  sphereLast();
  session = s.session_id;
  window.showMemoryBar();
  gauge(s.memory, s.compressing);
  // Of what it did so far, the last shows: the tool it called last, or its thinking; or,
  // nothing yet, its loading (it is still starting).
  const last = Math.max(0, ...(Array.isArray(s.tools) ? s.tools : []).map((t) => Number(t?.n) || 0));
  const mine = (run = newRun({ sid: s.session_id, seq: s.seq, no, draft: text.value, toolN: Math.max(0, last - 1), sent: true }));
  text.value = "";
  lockBox();
  metaIn(mine, s.meta);
  feed(mine, s.tools);
  if (!sphere.box.classList.contains("on")) {
    showTool({ name: last ? THINKING : LOADING });
    if (!last) mine.held = performance.now() + TOOL_HOLD_MS;
  }
  mine.timer = setTimeout(() => look(mine), LOOK_MS);
  // The chat's turns before it (`turn` of them, saved in the app's store), above it.
  const turn = Number(s.turn) || 0;
  if (!turn) return;
  const o = await ask({ type: "status", session_id: s.session_id, open: true });
  const c = o.ok ? o.result?.chat : null;
  if (!c || no !== chatNo || session !== s.session_id) return;
  const lines = turnsOf((Array.isArray(c.turns) ? c.turns : []).slice(0, turn));
  if (!lines.length) return;
  const atEnd = endOf() - messages.scrollTop < 4;
  messages.prepend(...lines);
  if (atEnd) messages.scrollTop = endOf();
};

// The panel opened with no task running (adopt) checks its last chat (the newest, as its
// History lists them) as a chat opened shows its last task (showChat): when that task
// ended on a question that still waits, the chat opens asking it again, as in the app,
// so a question is never lost by closing the panel or the app. Else the panel opens on
// a new chat, as always. A message sent, New chat or a chat from History come first.
const reopenAsking = async (no) => {
  const h = await ask({ type: "status", history: true });
  const id = h.ok && Array.isArray(h.result?.chats) ? h.result.chats[0]?.id : null;
  if (typeof id !== "string" || no !== chatNo || run || session) return;
  const r = await ask({ type: "status", session_id: id, open: true });
  if (no !== chatNo || run || session) return;
  const c = r.ok ? r.result?.chat : null;
  const turns = Array.isArray(c?.turns) ? c.turns : [];
  if (!turns.length || !turns[turns.length - 1].ask) return;
  session = id;
  showChat(c);
};

fit();
text.focus();
label();
document.dispatchEvent(new Event("chatinput:ready")); // the ring's script takes the ring over
loadModels(); // as the panel opens: the line to the app comes up, and fresh lists
adopt();
