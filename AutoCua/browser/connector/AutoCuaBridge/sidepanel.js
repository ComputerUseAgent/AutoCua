// The chat panel: Chrome's side panel, opened from the popup's Chat button (test.js).
// Chrome draws the panel's header (the name and the close button) itself.
// What is typed goes to the AutoCua app (background.js, over the app's line), which
// runs it as a Browser task. Meanwhile the box is locked as the app's is while its run
// goes, with the app's stop orb, and the round head of the app's terminal mode is under
// the message; at the end the agent's reply comes in on the left, over the head.
const $ = (id) => document.getElementById(id);
const form = $("composer");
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

// This chat's session in the app: the extension's own, never one of the app's chats
// (ui/service.py _run_extension_chat). The app names it with the answer to the first
// message; each later one sends it back, so the agent goes on with its memory and its
// tabs. New chat, or the panel opened again, starts a new one, unless the panel opens
// on a task still running: it goes on in that one's (adopt). `chatNo` counts the
// panel's chats, so what comes after a New chat stays out of the new one.
let session = null;
let chatNo = 0;

// The agent's round head, the app's terminal mode's own (tool_icons.js createMascot, 26 px
// as there; its eyes look around): from the first message on, the chat's last line, on
// the left, as the terminal's line is. Calm: always grey, its eyes always slow (owner: no
// colour), the same whether a task runs or not. New chat takes it away with the chat.
let sphere = null; // {row, head}
const sphereLast = () => {
  if (!sphere) {
    const row = Object.assign(document.createElement("div"), { className: "sphere" });
    const canvas = document.createElement("canvas");
    row.append(canvas);
    sphere = { row, head: window.CliToolIcons.createMascot(canvas, 26, { calm: true }) };
  }
  messages.append(sphere.row);
};
const dropSphere = () => {
  if (!sphere) return;
  sphere.head.dispose();
  sphere.row.remove();
  sphere = null;
};

// The chat: the messages sent on the right in the purple bubble, the agent's replies on
// the left, and the panel's own notes, each over the head. A new one scrolls into view
// from its top, so a long reply shows from its start.
const show = (el) => {
  messages.insertBefore(el, sphere ? sphere.row : null);
  messages.scrollTop = el.getBoundingClientRect().top - messages.getBoundingClientRect().top + messages.scrollTop - 14;
};
// While the box folds or opens (a task starting or ending), the chat keeps its end in
// view if it was there, so its last lines never go under the box.
let holdUntil = 0;
const holdEnd = () => {
  if (messages.scrollHeight - messages.clientHeight - messages.scrollTop < 4) holdUntil = performance.now() + 500;
};
new ResizeObserver(() => {
  if (performance.now() < holdUntil) messages.scrollTop = messages.scrollHeight;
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
// and the app has it (`stopOk`), the looks at it that failed in a row (`fails`), and
// what the box had in it when the panel took over a task already running (`draft`).
let run = null;

// The box locked, as the app's when its run starts (chat_input.js beginRun): it folds
// to one row, the Model button dims, the picker holds still, and the send orb goes and
// the stop orb comes (not for a task already stopping).
const lockBox = (stopOrb = true) => {
  closeMenus();
  openStrip(false);
  holdEnd();
  text.disabled = true;
  form.classList.add("agent-active");
  strip.classList.add("active");
  tell(sendFrame, "sendbtn:hide");
  if (stopOrb) tell(stopFrame, "pcbtn:show");
  fit();
};

// And open again, as the app's when its run ends (restoreIdle, agentComplete): the stop
// orb of a task that ran pops away (gone already after a Stop; one that never started
// fades with its frame, as the app's) and the send orb comes back. The text shows once
// the box has opened past the tools' row (folded, the Model button sits under the
// text's line). The box takes the keys again, unless a menu's key box has them.
let opening = null;
const restoreIdle = (started = true) => {
  holdEnd();
  text.disabled = false;
  form.classList.remove("agent-active");
  form.classList.add("opening");
  clearTimeout(opening);
  opening = setTimeout(() => form.classList.remove("opening"), 120);
  strip.classList.remove("active");
  if (started) tell(stopFrame, "pcbtn:vanish");
  tell(sendFrame, "sendbtn:show");
  fit();
  if (!document.activeElement?.closest(".menu")) text.focus();
};

// The task's end (`s`, the app's status, null when the app is gone): the box opens,
// with its reply on the left (after a Stop too, as the app's reply comes then), unless
// the chat is a new one now.
const finish = (mine, s) => {
  clearTimeout(mine.timer);
  run = null;
  const outcome = s && s.seq === mine.seq ? s.outcome : null;
  if (outcome && mine.no === chatNo) replied(outcome);
  restoreIdle();
  if (mine.draft && !text.value) {
    text.value = mine.draft;
    fit();
  }
};

// Stop, sent to the app till it has it (a Stop can go out before the app has said the
// task's session, and the line can fail).
const sendStop = (mine) => {
  if (mine.stopOk || mine.stopAsking || !mine.sid) return;
  mine.stopAsking = true;
  ask({ type: "stop", session_id: mine.sid }).then((r) => {
    mine.stopAsking = false;
    mine.stopOk = r.ok;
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
    if (mine.stopping) sendStop(mine);
    mine.timer = setTimeout(() => look(mine), LOOK_MS);
    return;
  }
  finish(mine, s);
};

// Stop (the stop orb, as the app's): the task stops at its next step (a model call under
// way ends first); its reply comes in once it has ended.
const stopRun = () => {
  const mine = run;
  if (!mine || mine.stopping) return;
  mine.stopping = true;
  sendStop(mine);
};

// New chat: the conversation goes and the panel starts empty again; a task running
// stops, as the app's New chat stops its run (the box opens once it has ended).
// History is a placeholder for now.
$("new-chat").addEventListener("click", () => {
  stopRun();
  session = null;
  chatNo++;
  dropSphere();
  messages.replaceChildren(hint);
  if (run) {
    run.draft = "";
    return;
  }
  text.value = "";
  fit();
  text.focus();
});

form.addEventListener("submit", (e) => {
  e.preventDefault();
  if (run) return; // the box is locked while a task runs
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
  said(value);
  text.value = "";
  const mine = (run = { sid: null, seq: 0, no: chatNo, stopping: false, fails: 0, timer: null });
  lockBox();
  ask({ type: "chat", text: value, provider: pick?.provider || null, model: pick?.model || null, speed, session_id: session }).then((r) => {
    if (run !== mine) return;
    if (!r.ok || typeof r.result?.session_id !== "string") {
      // Not started: the box opens with the message back in it, as the app's does.
      run = null;
      restoreIdle(false);
      if (mine.no === chatNo) {
        text.value = value;
        fit();
        note(`Not sent: ${r.ok ? "no answer from the app" : r.error}`);
      }
      return;
    }
    mine.sid = r.result.session_id;
    mine.seq = r.result.seq;
    if (mine.no === chatNo) session = mine.sid;
    if (mine.stopping) sendStop(mine);
    mine.timer = setTimeout(() => look(mine), LOOK_MS);
  });
});

// The panel opened while the extension's task runs (sent from this panel before it was
// closed, or from another window's): it shows that task locked, as the app's window
// shows a run it did not start (chat_input.js remoteRunStarted), can stop it, and goes
// on in its session.
const adopt = async () => {
  const no = chatNo;
  const r = await ask({ type: "status" });
  const s = r.ok && r.result;
  if (!s || !s.running || typeof s.session_id !== "string" || run || session || no !== chatNo) return;
  // Already stopping (its Stop, or a New chat, came before the panel was opened again):
  // nothing of it shows and its session is not taken up; the box stays locked till it
  // has ended, as after a Stop here.
  if (s.stopping) {
    const mine = (run = { sid: s.session_id, seq: s.seq, no: null, stopping: true, stopOk: true, fails: 0, timer: null, draft: text.value });
    text.value = "";
    lockBox(false);
    mine.timer = setTimeout(() => look(mine), LOOK_MS);
    return;
  }
  if (s.task) said(String(s.task));
  session = s.session_id;
  const mine = (run = { sid: s.session_id, seq: s.seq, no, stopping: false, fails: 0, timer: null, draft: text.value });
  text.value = "";
  lockBox();
  mine.timer = setTimeout(() => look(mine), LOOK_MS);
};

fit();
text.focus();
label();
loadModels(); // as the panel opens: the line to the app comes up, and fresh lists
adopt();
