// meta_data.js: the chat's meta data (owner, 2026-12-22), one box in each turn whose task
// wrote something, and it stays there, in the chats of History too. On top "Todo :", each of
// its lines a square and a number; under it the notes, a chain, as the app's tracking progress;
// last the data the task scraped, scrape1.txt, scrape2.txt, side by side, each with a
// preview that opens it where it stands. A press on its name folds it to just the name, and
// one more opens it again; it starts open. The app says what is in it (ui/service.py
// _ext_meta), its lines in HTML it made from the agent's Markdown (ui/markdown.py); the
// scraped data comes as text and goes in as text. Its look is in meta_data.css.
window.MetaData = (() => {
"use strict";

const EASE = "cubic-bezier(0.25, 0.8, 0.25, 1)";
const SWAP_MS = 340;
const el = (tag, className, props) => Object.assign(document.createElement(tag), { className, ...props });
const svg = (paths, width = 2) => `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="${width}" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${paths}</svg>`;
const TICK = svg(`<path d="M5 12.5l4.5 4.5L19 7.5"/>`, 3);
const FILE = svg(`<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5"/>`);
const DOWN = svg(`<path d="M12 4v11"/><path d="M7 10.5l5 5 5-5"/><path d="M5 20h14"/>`);
const CLOSE = svg(`<path d="M6 6l12 12"/><path d="M18 6L6 18"/>`);
const CHEVRON = svg(`<path d="M9 6l6 6-6 6"/>`, 2.5);

// One line of the to-do.
const newRow = () => {
  const row = el("div", "meta-task");
  const no = el("span", "meta-no");
  const text = el("div", "meta-words");
  row.append(el("span", "meta-square", { innerHTML: TICK }), no, text);
  return { row, no, text, said: null };
};
// What a line says. Said anew (rewrite_todo), the old words go up and out, and the new ones
// come up into their place.
const say = (r, t) => {
  const said = JSON.stringify([t.text, t.proof]);
  if (r.said === said) return;
  r.said = said;
  const line = el("div", "meta-line");
  line.append(el("span", "", { innerHTML: String(t.text) }));
  if (t.proof) line.append(": ", el("span", "meta-proof", { innerHTML: String(t.proof) }));
  const old = r.text.lastElementChild;
  r.text.append(line);
  if (!old) return;
  if (!r.row.isConnected || matchMedia("(prefers-reduced-motion: reduce)").matches) return old.remove();
  old.classList.add("out");
  const gone = () => old.remove();
  line.animate([{ transform: "translateY(100%)", opacity: 0 }, { transform: "none", opacity: 1 }], { duration: SWAP_MS, easing: EASE });
  old.animate([{ transform: "none", opacity: 1 }, { transform: "translateY(-100%)", opacity: 0 }], { duration: SWAP_MS, easing: EASE, fill: "forwards" }).finished.then(gone, gone);
};

// Scraped data laid out over lines: JSON with its keys, texts and numbers each in a colour.
const TOKEN = /("(?:[^"\\]|\\.)*")(?=(\s*:)?)|-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?|\b(?:true|false|null)\b/g;
const dataView = ({ text, json }) => {
  const view = el("div", "meta-data-view", { tabIndex: 0 });
  view.append(...String(text).split("\n").map((full) => {
    const body = full.trimStart();
    const line = el("div", "");
    line.style.setProperty("--in", full.length - body.length);
    if (!json) {
      line.textContent = body;
      return line;
    }
    let at = 0;
    for (const m of body.matchAll(TOKEN)) {
      line.append(body.slice(at, m.index));
      line.append(el("span", m[1] ? (m[2] ? "key" : "text") : /^[tfn]/.test(m[0]) ? "word" : "number", { textContent: m[0] }));
      at = m.index + m[0].length;
    }
    line.append(body.slice(at));
    return line;
  }));
  return view;
};
const save = (name, text) => {
  const href = URL.createObjectURL(new Blob([text], { type: "text/plain;charset=utf-8" }));
  el("a", "", { href, download: name }).click();
  setTimeout(() => URL.revokeObjectURL(href), 60000);
};

// The box of one turn. `live`: its task runs, so what comes in is animated. `move(change,
// also, into)`: the panel's, a change in the chat with its lines sliding to where they go
// (sidepanel.js moveChat). `load(id)`: a piece of scraped data from the app.
const create = ({ live, move, load }) => {
  const box = el("div", "meta" + (live ? " live" : ""));
  const section = (className, label) => {
    const head = el("div", "meta-label", { textContent: label });
    const list = el("div", className);
    box.append(head, list);
    return (some) => {
      head.hidden = list.hidden = !some;
      return list;
    };
  };
  const name = el("button", "meta-name", { type: "button", innerHTML: `Meta data${CHEVRON}` });
  name.setAttribute("aria-expanded", "true");
  name.addEventListener("click", () => {
    const shut = !box.classList.contains("shut");
    move(() => {
      box.classList.toggle("shut", shut);
      box.classList.toggle("again", !shut);
      name.setAttribute("aria-expanded", String(!shut));
    }, [], shut ? null : box);
  });
  box.append(name);
  const todo = section("meta-todo", "Todo :");
  const notes = section("meta-notes", "Notes :");
  const scrapes = section("meta-scrapes", "Scraped data :");
  const rows = new Map(); // the to-do's lines, by their number in the agent's list
  const files = new Set(); // the scraped data in it, by id
  const change = (what, into) => (box.isConnected ? move(what, box.querySelectorAll(".meta-label, .meta-task, .meta-note, .meta-file"), into) : what());

  const file = ({ id, name, title }) => {
    const part = el("div", "meta-file");
    const head = el("div", "meta-file-head");
    const open = el("button", "meta-file-name", { type: "button", title: String(title || name), innerHTML: FILE });
    open.append(el("span", "", { textContent: name }), el("span", "meta-file-show", { textContent: "preview" }));
    open.setAttribute("aria-expanded", "false");
    head.append(open);
    part.append(head);
    const tool = (label, icon, act) => {
      const b = el("button", "meta-file-tool", { type: "button", title: label, innerHTML: icon });
      b.setAttribute("aria-label", `${label} ${name}`);
      b.addEventListener("click", act);
      return b;
    };
    let shown = null; // what is open under its name, with its buttons
    let asking = false;
    const close = () => change(() => {
      shown.forEach((x) => x.remove());
      shown = null;
      part.classList.remove("open");
      open.setAttribute("aria-expanded", "false");
    });
    open.addEventListener("click", async () => {
      if (shown) return close();
      if (asking) return;
      asking = true;
      const r = await load(id);
      asking = false;
      if (shown || !part.isConnected) return;
      const data = r.ok ? r.result : { text: `Not shown: ${r.error}`, json: false };
      change(() => {
        const view = dataView(data);
        const tools = r.ok ? [tool("Download", DOWN, () => save(name, data.text))] : [];
        tools.push(tool("Close", CLOSE, close));
        head.append(...tools);
        part.append(view);
        shown = [...tools, view];
        part.classList.add("open");
        open.setAttribute("aria-expanded", "true");
      }, part);
    });
    return part;
  };

  // What the task wrote so far (the app's `meta`): what is new comes in, the rest stays.
  const paint = (meta) => change(() => {
    const tasks = meta.todo || [];
    const lines = todo(tasks.length);
    const kept = new Set(tasks.map((t) => t.n));
    for (const [n, r] of rows) {
      if (kept.has(n)) continue;
      r.row.remove();
      rows.delete(n);
    }
    tasks.forEach((t, i) => {
      let r = rows.get(t.n);
      if (!r) rows.set(t.n, (r = newRow()));
      if (lines.children[i] !== r.row) lines.insertBefore(r.row, lines.children[i] || null);
      r.no.textContent = String(i + 1);
      r.row.classList.toggle("done", !!t.done);
      say(r, t);
    });
    const written = meta.notes || [];
    const chain = notes(written.length);
    written.slice(chain.children.length).forEach((html) => chain.append(el("div", "meta-note md", { innerHTML: String(html) })));
    const scraped = meta.scrapes || [];
    const row = scrapes(scraped.length);
    for (const s of scraped) {
      if (files.has(s.id)) continue;
      files.add(s.id);
      row.append(file(s));
    }
  });
  return { box, paint };
};

return { create };
})();
