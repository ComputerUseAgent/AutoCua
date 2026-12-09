// The chat panel: Chrome's side panel, opened from the popup's Chat button (test.js).
// Chrome draws the panel's header (the name and the close button) itself.
// What is typed goes to the AutoCua app (background.js, over the app's line), which
// runs it as a Browser task; the panel says whether it started.
const $ = (id) => document.getElementById(id);
const text = $("text");
const messages = $("messages");
const hint = $("hint");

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
    $("composer").requestSubmit();
  }
});

// The send orb (send_button.html, the desktop app's own) says when it is clicked.
window.addEventListener("message", (e) => {
  if (e.source === $("orb").contentWindow && e.data === "sendbtn:clicked") $("composer").requestSubmit();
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
  if (add) b.append(Object.assign(document.createElement("span"), { className: "add", textContent: "Insert key" }));
  if (bin) b.append(Object.assign(document.createElement("span"), { className: "bin", title: "Delete the key", innerHTML: TRASH }));
  return b;
};

const closeMenus = () => {
  $("provider-menu").hidden = true;
  $("model-menu").hidden = true;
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

const choose = (p) => {
  pick = { provider: p.id, model: pick?.provider === p.id ? pick.model : null };
  save();
  label();
  closeMenus();
};

// Insert key: the row becomes a box for that provider's API key. Save (or Enter)
// hands it to the app, which writes it into its .env as its Settings' Save does;
// the provider is then ready, and picked.
const keyBox = (b, p) => {
  const box = Object.assign(document.createElement("div"), { className: "item edit" });
  const input = Object.assign(document.createElement("input"), { type: "password", placeholder: "Paste the API key", autocomplete: "off", spellcheck: false });
  const go = Object.assign(document.createElement("button"), { type: "button", className: "save", textContent: "Save", disabled: true });
  box.append(Object.assign(document.createElement("span"), { textContent: p.name }), input, go);
  b.replaceWith(box);
  input.focus();
  let err = null;
  input.addEventListener("input", () => { go.disabled = !input.value.trim(); });
  input.addEventListener("keydown", (e) => {
    if (e.key !== "Enter") return;
    e.preventDefault();
    if (!go.disabled) go.click();
  });
  go.addEventListener("click", async () => {
    const key = input.value.trim();
    if (!key) return;
    go.disabled = input.disabled = true;
    const r = await ask({ type: "key", provider: p.id, key });
    if (!r.ok) {
      go.disabled = input.disabled = false;
      input.focus();
      if (!err) box.after((err = line("")));
      err.textContent = `Not saved: ${r.error}`;
      return;
    }
    input.value = "";
    await loadModels();
    choose(providers.find((x) => x.id === p.id) || p);
  });
};

// The bin: the app takes that provider's key out of its .env, as the bin in its
// Settings does. The menu stays open, the row with Insert key again.
const dropKey = async (b, p) => {
  b.disabled = true;
  const r = await ask({ type: "key", provider: p.id, delete: true });
  b.disabled = false;
  if (!r.ok) {
    let n = b.nextElementSibling;
    if (!n || !n.classList.contains("note")) b.after((n = line("")));
    n.textContent = `Not deleted: ${r.error}`;
    return;
  }
  await loadModels();
  const menu = $("provider-menu");
  if (!menu.hidden && !menu.querySelector(".edit")) fillProviders(menu);
};

// Every provider: one with no key saved has Insert key, one with a key a bin.
const fillProviders = (menu) => menu.replaceChildren(...providers.map((p) => {
  const b = row(p.name, {
    on: p.id === pick?.provider,
    add: !p.ready,
    bin: !!p.has_key,
    dot: p.id === "ollama" ? (p.online ? "online" : "offline") : "",
    title: p.id === "ollama" ? (p.online ? "Ollama is online" : "Ollama is offline") : "",
  });
  b.addEventListener("click", (e) => {
    if (e.target.closest(".bin")) dropKey(b, p);
    else if (p.ready) choose(p);
    else keyBox(b, p);
  });
  return b;
}));

// The picked provider's models.
const fillModels = (menu) => {
  const p = providers.find((x) => x.id === pick?.provider);
  if (!p) return menu.replaceChildren(line("Pick an AI provider first."));
  if (!p.models.length) return menu.replaceChildren(line("No models."));
  menu.replaceChildren(...p.models.map((m) => {
    const b = row(m.display_name, { on: m.id === pick.model });
    b.addEventListener("click", () => {
      pick = { provider: p.id, model: m.id };
      save();
      label();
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

$("provider").addEventListener("click", () => openMenu($("provider-menu"), fillProviders));
$("model").addEventListener("click", () => openMenu($("model-menu"), fillModels));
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

// New chat: the conversation goes and the panel starts empty again.
// History is a placeholder for now.
$("new-chat").addEventListener("click", () => {
  messages.replaceChildren(hint);
  text.value = "";
  fit();
  text.focus();
});

const note = (t) => {
  messages.append(Object.assign(document.createElement("div"), { className: "note", textContent: t }));
  messages.scrollTop = messages.scrollHeight;
};

$("composer").addEventListener("submit", (e) => {
  e.preventDefault();
  const value = text.value.trim();
  if (!value) return;
  const chosen = providers.find((x) => x.id === pick?.provider);
  if (chosen && !chosen.ready) {
    note(`Insert the ${chosen.name} key first.`);
    return;
  }
  if (pick?.provider && !pick.model) {
    note("Pick a model first.");
    return;
  }
  hint.remove();
  messages.append(Object.assign(document.createElement("div"), { className: "msg me", textContent: value }));
  messages.scrollTop = messages.scrollHeight;
  text.value = "";
  fit();
  text.focus();
  ask({ type: "chat", text: value, provider: pick?.provider || null, model: pick?.model || null, speed }).then((r) => {
    note(r.ok ? "Sent: the AutoCua app is running it." : `Not sent: ${r.error}`);
  });
});

fit();
text.focus();
label();
loadModels(); // as the panel opens: the line to the app comes up, and fresh lists
