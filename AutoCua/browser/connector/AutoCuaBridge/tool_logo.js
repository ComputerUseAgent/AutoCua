// tool_logo.js: the side panel's tool box animations (sidepanel.js), from the owner's
// ToolAnimation.tsx, written out in plain JavaScript because the extension runs no React.
// For each Browser tool: a grey icon, a stack of SVG layers that CSS moves by transform
// and opacity only (the GPU does the work, no frame loop), and its 20 lines. A line slides
// in and shines twice. The two states that are not tools, each with its 20 lines: loading
// (`waiting`, the file's key), the Waiting loader, all CSS; and thinking (`thinking`), the
// breathing orb, one small canvas at 30 fps. The file's icons, CSS, timings and lines are
// here as they are; only what React did is plain DOM below, and each part's CSS goes into
// the page once instead of in a <style> with every icon. Left out: the rotating StatusText
// (the panel changes the lines itself, LINE_MS apart) and the gallery.
window.ToolLogo = (() => {
"use strict";

const GREY = "#7A7A7A";
const WHITE = "#FFFFFF";

/* ------------------------------------------------------------------ */
/* Waiting                                                             */
/* ------------------------------------------------------------------ */

// Based on a loader from Uiverse.io by SchawnnahJ, in one grey.
//
// The original animates width and box-shadow, which repaints every frame.
// Here each of its four pills is built from two round caps and a middle bar
// that only move and stretch with transform, so the GPU does all the work.
// The four pills are one pill rotated 0, 90, 180 and 270 degrees.

const WAITING_CSS = `
.waiting{position:relative;display:inline-block;flex-shrink:0;width:2.5em;height:2.5em;transform:rotate(165deg)}
.waiting-arm{position:absolute;inset:0;opacity:.75}
.waiting-arm:nth-of-type(2){transform:rotate(90deg)}
.waiting-arm:nth-of-type(3){transform:rotate(180deg)}
.waiting-arm:nth-of-type(4){transform:rotate(270deg)}
.waiting-arm>i{--t:var(--waiting-thick,.3em);position:absolute;left:50%;top:50%;width:var(--t);height:var(--t);margin:calc(var(--t) / -2) 0 0 calc(var(--t) / -2);background:currentColor;will-change:transform;animation:2s infinite;animation-duration:var(--waiting-speed,2s)}
.waiting-arm>i:nth-child(1){border-radius:50%;animation-name:waiting-cap-a}
.waiting-arm>i:nth-child(2){border-radius:50%;animation-name:waiting-cap-b}
.waiting-arm>i:nth-child(3){width:1em;margin-left:-.5em;animation-name:waiting-bar}
.waiting[data-paused] i{animation-play-state:paused}
@keyframes waiting-cap-a{0%{transform:translate(1em,-.5em)}35%{transform:translate(-1em,-.5em)}70%{transform:translate(-1em,-.5em)}100%{transform:translate(1em,-.5em)}}
@keyframes waiting-cap-b{0%{transform:translate(1em,-.5em)}35%{transform:translate(1em,-.5em)}70%{transform:translate(-1em,-.5em)}100%{transform:translate(1em,-.5em)}}
@keyframes waiting-bar{0%{transform:translate(1em,-.5em) scaleX(0)}35%{transform:translate(0,-.5em) scaleX(2)}70%{transform:translate(-1em,-.5em) scaleX(0)}100%{transform:translate(1em,-.5em) scaleX(0)}}
@media (prefers-reduced-motion:reduce){.waiting i{animation-play-state:paused;animation-delay:calc(var(--waiting-speed,2s) * -0.35)}}
`;

/* ------------------------------------------------------------------ */
/* Breathing orb                                                       */
/* ------------------------------------------------------------------ */

// The original's tuned presets for the breathing state, plus `spread`: how far
// the lanes fan out from the ring, which sets how long each spoke is. The
// original used 0.375 at 64 and less below; longer spokes read better small.
const ORB_PRESETS = {
  64: { speed: 3.24, count: 0.25, scale: 0.956, bandMul: 3.627, wobMul: 0.368, spread: 0.6 },
  32: { speed: 3.5517, count: 0.0678, scale: 1.31, bandMul: 3.8265, wobMul: 0.4751, spread: 0.72 },
  20: { speed: 3.78, count: 0.028, scale: 1.622, bandMul: 3.968, wobMul: 0.565, spread: 0.78 },
};

// Ring radius as a share of half the box. The original used 0.78.
const ORB_RADIUS = 0.88;

const TAU = Math.PI * 2;
const REDUCED_MOTION_T = 0.6;
const orbCache = new Map();

function pickPreset(size) {
  return size >= 48 ? 64 : size >= 26 ? 32 : 20;
}

// Everything that does not change over time, computed once per preset.
function orbGeometry(D) {
  const cached = orbCache.get(D);
  if (cached) return cached;

  const p = ORB_PRESETS[D];
  const rt = Math.sqrt(p.count);
  const lanes = Math.max(1, Math.round(Math.max(2, Math.round(5 * rt)) * p.bandMul));
  const segs = Math.max(2, Math.round(88 * rt));
  const n = lanes * segs;
  const C = D / 2;
  const R = C * ORB_RADIUS;
  const wobMul = p.wobMul;

  const tilt = 0.3;
  const sT = Math.sin(tilt);
  const cT = Math.cos(tilt);
  const bVY = Math.cos(-tilt);
  const bVZ = Math.sin(-tilt);
  const mid = (lanes - 1) / 2;

  const g = {
    D,
    C,
    R,
    speed: p.speed,
    rBase: 1.1 * p.scale,
    rDepth: 1.7 * p.scale,
    rs: Math.pow(D / 300, 0.6),
    wobMul,
    baseR: R / (1 + 0.85 * 0.23 * wobMul),
    n,
    ang: new Float32Array(n),
    lane: new Float32Array(n),
    edge: new Float32Array(n),
    ux: new Float32Array(n),
    py: new Float32Array(n),
    pz: new Float32Array(n),
    order: [],
  };

  let i = 0;
  for (let w = 0; w < lanes; w++) {
    const laneOff = ((w - mid) / Math.max(1, mid)) * p.spread;
    const edge = Math.abs(w - mid) / Math.max(1, mid);
    for (let s = 0; s < segs; s++) {
      const a = (s / segs) * TAU;
      const x = Math.cos(a);
      const y = bVY * Math.sin(a) - bVZ * laneOff;
      const z = bVZ * Math.sin(a) + bVY * laneOff;
      const l = Math.sqrt(x * x + y * y + z * z);
      const uy = y / l;
      const uz = z / l;
      g.ang[i] = a;
      g.lane[i] = w;
      g.edge[i] = edge;
      g.ux[i] = x / l;
      g.py[i] = uy * cT - uz * sT;
      g.pz[i] = uy * sT + uz * cT;
      g.order.push(i);
      i++;
    }
  }
  // far to near, so nearer dots paint on top
  g.order.sort((a, b) => g.pz[a] - g.pz[b]);
  orbCache.set(D, g);
  return g;
}

/* ------------------------------------------------------------------ */
/* Todo icons: todo_list, update_todo, rewrite_todo                    */
/* ------------------------------------------------------------------ */

// All three share one drawing: a small list of three rows, each a checkbox
// and a line, in a 10 x 10 em box (1em = size / 10).

const TODO_KEYS = { list: "todo_list", update: "update_todo", rewrite: "rewrite_todo" };

// Row centres in em, and line lengths (the last row is shorter).
const TODO_ROW_Y = [2.1, 5, 7.9];
const TODO_LINE_W = [5.5, 5.5, 4.2];

const TODO_CSS = `
.todo{position:relative;display:inline-block;flex-shrink:0;width:10em;height:10em}
.todo>i{position:absolute;display:block;box-sizing:border-box;animation:var(--todo-speed,3.2s) infinite}
.todo-box{left:.5em;width:2.4em;height:2.4em;border:.55em solid currentColor;border-radius:.55em}
.todo-line{left:4em;height:.9em;border-radius:.45em;background:currentColor;transform-origin:0 50%}
.todo-fill{left:.5em;width:2.4em;height:2.4em;border-radius:.55em;background:currentColor;transform:scale(0)}
.todo-tick{left:1.33em;width:.75em;height:1.3em;border-right:.42em solid var(--todo-bg,#fff);border-bottom:.42em solid var(--todo-bg,#fff);transform:rotate(45deg) scale(0)}
.todo-caret{left:3.72em;width:.55em;height:2em;border-radius:.3em;background:currentColor;opacity:0}
.todo-rewrite>i{animation-duration:var(--todo-speed,3.6s)}
.todo-list .todo-box,.todo-list .todo-line,.todo-update .todo-fill,.todo-update .todo-tick,.todo-update .todo-line,.todo-rewrite .todo-line,.todo-rewrite .todo-caret{will-change:transform,opacity}
.todo-list .r0.todo-box{animation-name:tl-box0}.todo-list .r1.todo-box{animation-name:tl-box1}.todo-list .r2.todo-box{animation-name:tl-box2}
.todo-list .r0.todo-line{animation-name:tl-line0}.todo-list .r1.todo-line{animation-name:tl-line1}.todo-list .r2.todo-line{animation-name:tl-line2}
.todo-update .r0.todo-fill{animation-name:tu-fill0}.todo-update .r1.todo-fill{animation-name:tu-fill1}.todo-update .r2.todo-fill{animation-name:tu-fill2}
.todo-update .r0.todo-tick{animation-name:tu-tick0}.todo-update .r1.todo-tick{animation-name:tu-tick1}.todo-update .r2.todo-tick{animation-name:tu-tick2}
.todo-update .r0.todo-line{animation-name:tu-line0}.todo-update .r1.todo-line{animation-name:tu-line1}.todo-update .r2.todo-line{animation-name:tu-line2}
.todo-rewrite .r0.todo-line{animation-name:tr-line0}.todo-rewrite .r1.todo-line{animation-name:tr-line1}.todo-rewrite .r2.todo-line{animation-name:tr-line2}
.todo-rewrite .r0.todo-caret{animation-name:tr-caret0}.todo-rewrite .r1.todo-caret{animation-name:tr-caret1}.todo-rewrite .r2.todo-caret{animation-name:tr-caret2}
.todo[data-paused]>i{animation-play-state:paused}

@keyframes tl-box0{0%,4%{transform:scale(0);opacity:0}10%{transform:scale(1.15);opacity:1}14%,84%{transform:scale(1);opacity:1}94%,100%{transform:scale(1);opacity:0}}
@keyframes tl-box1{0%,24%{transform:scale(0);opacity:0}30%{transform:scale(1.15);opacity:1}34%,84%{transform:scale(1);opacity:1}94%,100%{transform:scale(1);opacity:0}}
@keyframes tl-box2{0%,44%{transform:scale(0);opacity:0}50%{transform:scale(1.15);opacity:1}54%,84%{transform:scale(1);opacity:1}94%,100%{transform:scale(1);opacity:0}}
@keyframes tl-line0{0%,10%{transform:scaleX(0);opacity:1}24%,84%{transform:scaleX(1);opacity:1}94%,100%{transform:scaleX(1);opacity:0}}
@keyframes tl-line1{0%,30%{transform:scaleX(0);opacity:1}44%,84%{transform:scaleX(1);opacity:1}94%,100%{transform:scaleX(1);opacity:0}}
@keyframes tl-line2{0%,50%{transform:scaleX(0);opacity:1}64%,84%{transform:scaleX(1);opacity:1}94%,100%{transform:scaleX(1);opacity:0}}

@keyframes tu-fill0{0%,6%{transform:scale(0);opacity:1}12%{transform:scale(1.12);opacity:1}16%,84%{transform:scale(1);opacity:1}94%{transform:scale(1);opacity:0}100%{transform:scale(0);opacity:0}}
@keyframes tu-fill1{0%,30%{transform:scale(0);opacity:1}36%{transform:scale(1.12);opacity:1}40%,84%{transform:scale(1);opacity:1}94%{transform:scale(1);opacity:0}100%{transform:scale(0);opacity:0}}
@keyframes tu-fill2{0%,54%{transform:scale(0);opacity:1}60%{transform:scale(1.12);opacity:1}64%,84%{transform:scale(1);opacity:1}94%{transform:scale(1);opacity:0}100%{transform:scale(0);opacity:0}}
@keyframes tu-tick0{0%,10%{transform:rotate(45deg) scale(0);opacity:1}16%{transform:rotate(45deg) scale(1.2);opacity:1}20%,84%{transform:rotate(45deg) scale(1);opacity:1}94%{transform:rotate(45deg) scale(1);opacity:0}100%{transform:rotate(45deg) scale(0);opacity:0}}
@keyframes tu-tick1{0%,34%{transform:rotate(45deg) scale(0);opacity:1}40%{transform:rotate(45deg) scale(1.2);opacity:1}44%,84%{transform:rotate(45deg) scale(1);opacity:1}94%{transform:rotate(45deg) scale(1);opacity:0}100%{transform:rotate(45deg) scale(0);opacity:0}}
@keyframes tu-tick2{0%,58%{transform:rotate(45deg) scale(0);opacity:1}64%{transform:rotate(45deg) scale(1.2);opacity:1}68%,84%{transform:rotate(45deg) scale(1);opacity:1}94%{transform:rotate(45deg) scale(1);opacity:0}100%{transform:rotate(45deg) scale(0);opacity:0}}
@keyframes tu-line0{0%,14%{opacity:1}20%,84%{opacity:.35}94%,100%{opacity:1}}
@keyframes tu-line1{0%,38%{opacity:1}44%,84%{opacity:.35}94%,100%{opacity:1}}
@keyframes tu-line2{0%,62%{opacity:1}68%,84%{opacity:.35}94%,100%{opacity:1}}

@keyframes tr-line0{0%,6%{transform:scaleX(1)}14%{transform:scaleX(0)}26%,100%{transform:scaleX(1)}}
@keyframes tr-line1{0%,36%{transform:scaleX(1)}44%{transform:scaleX(0)}56%,100%{transform:scaleX(1)}}
@keyframes tr-line2{0%,66%{transform:scaleX(1)}74%{transform:scaleX(0)}86%,100%{transform:scaleX(1)}}
@keyframes tr-caret0{0%,4%{transform:translateX(5.5em);opacity:0}6%{transform:translateX(5.5em);opacity:1}14%{transform:translateX(0);opacity:1}26%{transform:translateX(5.5em);opacity:1}29%,100%{transform:translateX(5.5em);opacity:0}}
@keyframes tr-caret1{0%,34%{transform:translateX(5.5em);opacity:0}36%{transform:translateX(5.5em);opacity:1}44%{transform:translateX(0);opacity:1}56%{transform:translateX(5.5em);opacity:1}59%,100%{transform:translateX(5.5em);opacity:0}}
@keyframes tr-caret2{0%,64%{transform:translateX(4.2em);opacity:0}66%{transform:translateX(4.2em);opacity:1}74%{transform:translateX(0);opacity:1}86%{transform:translateX(4.2em);opacity:1}89%,100%{transform:translateX(4.2em);opacity:0}}

@media (prefers-reduced-motion:reduce){
.todo>i{animation-play-state:paused}
.todo-list>i,.todo-update>i{animation-delay:calc(var(--todo-speed,3.2s) * -0.7)}
.todo-rewrite>i{animation-delay:calc(var(--todo-speed,3.6s) * -0.3)}
}
`;

/* ------------------------------------------------------------------ */
/* Tool icons: one per browser tool                                    */
/* ------------------------------------------------------------------ */

// Every tool icon is drawn on a 24 x 24 grid in the same grey line style.
// An icon is a stack of layers. Each layer is a full-size SVG that holds
// one part of the drawing, and only the layer's transform and opacity are
// animated, so the GPU does the work.

// Grid units to % of the box, so transforms scale with the icon size.
const P = (u) => `${Math.round((u / 24) * 100000) / 1000}%`;
const T = (x, y = 0) => `translate(${P(x)},${P(y)})`;
const O = (x, y) => `${P(x)} ${P(y)}`;

function sparkle(cx, cy, r) {
  const k = r * 0.18;
  return `M${cx} ${cy - r}Q${cx + k} ${cy - k} ${cx + r} ${cy}Q${cx + k} ${cy + k} ${cx} ${cy + r}Q${cx - k} ${cy + k} ${cx - r} ${cy}Q${cx - k} ${cy - k} ${cx} ${cy - r}Z`;
}

function flash(start) {
  return `0%,${start}%{opacity:0}${start + 4}%,${start + 10}%{opacity:1}${start + 16}%,100%{opacity:0}`;
}

const WINDOW = `<rect x="3" y="4" width="18" height="16" rx="2.5"/><path d="M3 9h18"/>`;

const CURSOR = `<path d="M7.5 7v13.2l3.45-3.3 2.65 5.1 2.3-1.2-2.5-5.1 4.7-.1z" fill="currentColor" stroke-width="1.5"/>`;

const TOOL_ICON_DEFS = {
  // A plus pops into a browser window while a new tab slides into the tab bar.
  new_tab: {
    dur: 2.4,
    still: 0.5,
    layers: [
      { draw: WINDOW },
      {
        draw: `<rect x="5" y="5.75" width="5" height="1.5" rx=".75" fill="currentColor" stroke="none"/>`,
        frames: `0%,10%{transform:${T(4)};opacity:0}30%,70%{transform:none;opacity:1}85%,100%{transform:none;opacity:0}`,
      },
      {
        draw: `<path d="M12 11.5v6M9 14.5h6"/>`,
        origin: O(12, 14.5),
        frames: `0%,8%{transform:scale(0) rotate(-90deg);opacity:0}24%{transform:scale(1.2) rotate(0deg);opacity:1}32%,70%{transform:scale(1) rotate(0deg);opacity:1}85%,100%{transform:scale(1) rotate(0deg);opacity:0}`,
      },
    ],
  },

  // The active tab slides between two tabs and the page content swaps.
  switch_tab: {
    dur: 2.8,
    still: 0.2,
    layers: [
      {
        draw: `<rect x="3" y="8" width="18" height="12" rx="2.5"/><path d="M4.5 8V5.5A1.5 1.5 0 0 1 6 4h3.5A1.5 1.5 0 0 1 11 5.5V8M13 8V5.5A1.5 1.5 0 0 1 14.5 4H18a1.5 1.5 0 0 1 1.5 1.5V8"/>`,
      },
      {
        draw: `<path d="M4.5 8V5.5A1.5 1.5 0 0 1 6 4h3.5A1.5 1.5 0 0 1 11 5.5V8z" fill="currentColor"/>`,
        frames: `0%,30%{transform:none}45%,80%{transform:${T(8.5)}}95%,100%{transform:none}`,
      },
      {
        draw: `<path d="M7 12.5h10M7 16h6"/>`,
        frames: `0%,30%{opacity:1}38%,87%{opacity:0}95%,100%{opacity:1}`,
      },
      {
        draw: `<path d="M7 12.5h6M7 16h10"/>`,
        frames: `0%,37%{opacity:0}45%,80%{opacity:1}88%,100%{opacity:0}`,
      },
    ],
  },

  // A cross appears, then the window shrinks away and comes back.
  close_tab: {
    dur: 2.6,
    still: 0.3,
    layers: [
      {
        draw: WINDOW,
        frames: `0%,40%{transform:none;opacity:1}55%,75%{transform:scale(.7);opacity:0}90%,100%{transform:none;opacity:1}`,
      },
      {
        draw: `<path d="M9.5 12l5 5M14.5 12l-5 5"/>`,
        origin: O(12, 14.5),
        frames: `0%,8%{transform:scale(0) rotate(-90deg);opacity:1}22%{transform:scale(1.2) rotate(0deg);opacity:1}28%,40%{transform:scale(1) rotate(0deg);opacity:1}55%,100%{transform:scale(.6) rotate(0deg);opacity:0}`,
      },
    ],
  },

  // The address in the address bar slides out and a new one slides in.
  update_tab: {
    dur: 2.8,
    still: 0.2,
    layers: [
      {
        draw: `<rect x="3" y="4" width="18" height="16" rx="2.5"/><rect x="5.5" y="6.5" width="13" height="3.5" rx="1.75" stroke-width="1.6"/>`,
      },
      {
        draw: `<path d="M8 8.25h7" stroke-width="1.6"/>`,
        frames: `0%,35%{transform:none;opacity:1}50%{transform:${T(-3)};opacity:0}85%{transform:${T(3)};opacity:0}100%{transform:none;opacity:1}`,
      },
      {
        draw: `<path d="M8 8.25h4.5" stroke-width="1.6"/>`,
        frames: `0%,35%{transform:${T(3)};opacity:0}50%,85%{transform:none;opacity:1}100%{transform:${T(-3)};opacity:0}`,
      },
      {
        draw: `<path d="M7 13.5h10M7 16.5h6.5"/>`,
        frames: `0%,35%{opacity:1}45%{opacity:.2}58%,85%{opacity:1}93%{opacity:.2}100%{opacity:1}`,
      },
    ],
  },

  // A reload arrow turns once, then rests.
  navigate_tab: {
    dur: 2.2,
    still: 0,
    layers: [
      {
        draw: `<path d="M19.5 12a7.5 7.5 0 1 1-2.2-5.3"/><path d="M17.8 3.2v3.8H14"/>`,
        ease: "cubic-bezier(.6,0,.3,1)",
        frames: `0%{transform:rotate(0deg)}60%,100%{transform:rotate(360deg)}`,
      },
    ],
  },

  // The pointer presses and a ring ripples out from its tip.
  click: {
    dur: 2,
    still: 0.4,
    layers: [
      {
        draw: `<circle cx="7.5" cy="7" r="5" stroke-width="1.6"/>`,
        origin: O(7.5, 7),
        ease: "ease-out",
        frames: `0%,24%{transform:scale(.2);opacity:0}30%{transform:scale(.4);opacity:1}75%,100%{transform:scale(1.3);opacity:0}`,
      },
      {
        draw: CURSOR,
        origin: O(7.5, 7),
        frames: `0%,18%{transform:none}26%{transform:scale(.86)}36%,100%{transform:none}`,
      },
    ],
  },

  // The pointer stays pressed while a dashed ring turns around its tip.
  hold_click: {
    dur: 2.8,
    still: 0.45,
    layers: [
      {
        draw: `<circle cx="7.5" cy="7" r="5.5" stroke-width="1.6" stroke-dasharray="2.2 2.4"/>`,
        origin: O(7.5, 7),
        ease: "linear",
        frames: `0%,14%{transform:scale(.3) rotate(0deg);opacity:0}24%{transform:scale(1) rotate(30deg);opacity:1}64%{transform:scale(1) rotate(180deg);opacity:1}74%,100%{transform:scale(1.3) rotate(210deg);opacity:0}`,
      },
      {
        draw: `<circle cx="7.5" cy="7" r="2" fill="currentColor" stroke="none"/>`,
        origin: O(7.5, 7),
        frames: `0%,14%{transform:scale(0);opacity:0}22%,64%{transform:scale(1);opacity:.5}72%,100%{transform:scale(0);opacity:0}`,
      },
      {
        draw: CURSOR,
        origin: O(7.5, 7),
        frames: `0%,12%{transform:none}20%,64%{transform:scale(.86)}72%,100%{transform:none}`,
      },
    ],
  },

  // The pointer takes hold of a card, carries it over and lets it go.
  ground_drag: {
    dur: 2.6,
    still: 0.3,
    layers: [
      {
        draw: `<rect x="3.5" y="3" width="8" height="8" rx="2" stroke-width="1.6"/>`,
        frames: `0%,24%{transform:none;opacity:1}56%,84%{transform:${T(8)};opacity:1}92%{transform:${T(8)};opacity:0}93%{transform:none;opacity:0}100%{transform:none;opacity:1}`,
      },
      {
        draw: CURSOR,
        origin: O(7.5, 7),
        frames: `0%,12%{transform:${T(0)} scale(1);opacity:1}20%,24%{transform:${T(0)} scale(.86);opacity:1}56%,64%{transform:${T(8)} scale(.86);opacity:1}72%,84%{transform:${T(8)} scale(1);opacity:1}92%{transform:${T(8)} scale(1);opacity:0}93%{transform:${T(0)} scale(1);opacity:0}100%{transform:${T(0)} scale(1);opacity:1}`,
      },
    ],
  },

  // Text is typed into a field in steps, with the caret following, then a blink.
  input: {
    dur: 2.6,
    still: 0.7,
    layers: [
      { draw: `<rect x="2.5" y="7" width="19" height="10" rx="3"/>` },
      {
        draw: `<path d="M6 12h9"/>`,
        origin: O(6, 12),
        ease: "steps(6,end)",
        frames: `0%,8%{transform:scaleX(0);opacity:1}56%,86%{transform:scaleX(1);opacity:1}94%,100%{transform:scaleX(1);opacity:0}`,
      },
      {
        draw: `<path d="M7.5 9.5v5" stroke-width="1.6"/>`,
        ease: "steps(6,end)",
        frames: `0%,8%{transform:none;opacity:1}56%{transform:${T(9)};opacity:1}62%{transform:${T(9)};opacity:0}68%{transform:${T(9)};opacity:1}74%{transform:${T(9)};opacity:0}80%,86%{transform:${T(9)};opacity:1}94%{transform:${T(9)};opacity:0}100%{transform:none;opacity:0}`,
      },
    ],
  },

  // A padlock opens and snaps shut with a soft pulse.
  vault: {
    dur: 2.6,
    still: 0.05,
    layers: [
      {
        draw: `<rect x="5" y="11" width="14" height="10" rx="2.5"/><circle cx="12" cy="15.5" r="1.3" fill="currentColor" stroke="none"/><path d="M12 16.5v2" stroke-width="1.6"/>`,
      },
      {
        draw: `<path d="M8.5 11V8a3.5 3.5 0 0 1 7 0v3"/>`,
        frames: `0%,12%{transform:none}28%,55%{transform:${T(0, -3)}}64%{transform:${T(0, 0.6)}}70%,100%{transform:none}`,
      },
      {
        draw: `<circle cx="12" cy="15.5" r="2.6" fill="currentColor" stroke="none"/>`,
        origin: O(12, 15.5),
        frames: `0%,64%{transform:scale(0);opacity:0}70%{transform:scale(1);opacity:.35}84%,100%{transform:scale(1.2);opacity:0}`,
      },
    ],
  },

  // Keys on a keyboard light up one after another, then the space bar.
  keyboard: {
    dur: 2.4,
    still: 0.3,
    layers: [
      {
        draw: `<rect x="2" y="6" width="20" height="12" rx="2.5"/><path d="M5.5 9.75h.01M8.75 9.75h.01M12 9.75h.01M15.25 9.75h.01M18.5 9.75h.01M7.1 12.5h.01M10.4 12.5h.01M13.6 12.5h.01M16.9 12.5h.01M8 15.25h8"/>`,
      },
      { draw: `<rect x="7.45" y="8.45" width="2.6" height="2.6" rx=".7" fill="currentColor" stroke="none"/>`, frames: flash(8) },
      { draw: `<rect x="12.3" y="11.2" width="2.6" height="2.6" rx=".7" fill="currentColor" stroke="none"/>`, frames: flash(26) },
      { draw: `<rect x="17.2" y="8.45" width="2.6" height="2.6" rx=".7" fill="currentColor" stroke="none"/>`, frames: flash(44) },
      { draw: `<rect x="7" y="14" width="10" height="2.5" rx="1.25" fill="currentColor" stroke="none"/>`, frames: flash(64) },
    ],
  },

  // A dialog pops up over the page, its OK button is pressed and it closes.
  dialog: {
    dur: 2.8,
    still: 0.4,
    layers: [
      { draw: `<rect x="2.5" y="3" width="19" height="18" rx="2.5" opacity=".3" stroke-width="1.6"/>` },
      {
        draw: `<rect x="5" y="7" width="14" height="10.5" rx="2" style="fill:var(--ti-bg, #fff)"/><path d="M8 10.5h8"/><path d="M8.5 14.5h2" stroke-width="1.6"/><rect x="12.8" y="13.4" width="4.2" height="2.2" rx="1.1" stroke-width="1.4"/>`,
        frames: `0%{transform:scale(.6);opacity:0}12%{transform:scale(1.06);opacity:1}18%,62%{transform:scale(1);opacity:1}74%,100%{transform:scale(.85);opacity:0}`,
      },
      {
        draw: `<rect x="12.8" y="13.4" width="4.2" height="2.2" rx="1.1" fill="currentColor" stroke="none"/>`,
        frames: `0%,40%{opacity:0}46%,56%{opacity:1}62%,100%{opacity:0}`,
      },
    ],
  },

  // A terminal prompt nudges and output lines are written out.
  run_script: {
    dur: 2.6,
    still: 0.7,
    layers: [
      { draw: `<rect x="2.5" y="4" width="19" height="16" rx="2.5"/>` },
      {
        draw: `<path d="M6.5 9l3 3-3 3"/>`,
        frames: `0%,8%{transform:none}14%{transform:${T(1)}}20%,100%{transform:none}`,
      },
      {
        draw: `<path d="M12 12h5"/>`,
        origin: O(12, 12),
        frames: `0%,18%{transform:scaleX(0);opacity:1}36%,84%{transform:scaleX(1);opacity:1}94%,100%{transform:scaleX(1);opacity:0}`,
      },
      {
        draw: `<path d="M6.5 17.5h9"/>`,
        origin: O(6.5, 17.5),
        frames: `0%,40%{transform:scaleX(0);opacity:1}60%,84%{transform:scaleX(1);opacity:1}94%,100%{transform:scaleX(1);opacity:0}`,
      },
    ],
  },

  // A chevron bounces and one more line appears under the list.
  more: {
    dur: 2.4,
    still: 0.6,
    layers: [
      { draw: `<path d="M5 5h14M5 9h10"/>` },
      {
        draw: `<path d="M5 13h12"/>`,
        frames: `0%,30%{transform:${T(0, -2)};opacity:0}50%,80%{transform:none;opacity:1}95%,100%{transform:none;opacity:0}`,
      },
      {
        draw: `<path d="M8.5 17.5l3.5 3.5 3.5-3.5"/>`,
        frames: `0%{transform:none}12%{transform:${T(0, 1.6)}}24%{transform:none}36%{transform:${T(0, 1.6)}}48%,100%{transform:none}`,
      },
    ],
  },

  // A small page drops into a database, which glows as it lands.
  index: {
    dur: 2.8,
    still: 0.25,
    layers: [
      {
        draw: `<ellipse cx="12" cy="13" rx="7" ry="2.5"/><path d="M5 13v5.5c0 1.4 3.1 2.5 7 2.5s7-1.1 7-2.5V13"/><path d="M5 15.75c0 1.4 3.1 2.5 7 2.5s7-1.1 7-2.5"/>`,
      },
      {
        draw: `<ellipse cx="12" cy="13" rx="7" ry="2.5" fill="currentColor" stroke="none"/>`,
        frames: `0%,50%{opacity:0}58%{opacity:.4}75%,100%{opacity:0}`,
      },
      {
        draw: `<rect x="8.5" y="2.5" width="7" height="6.5" rx="1.2" style="fill:var(--ti-bg, #fff)"/><path d="M10.5 5h3M10.5 7h2" stroke-width="1.4"/>`,
        origin: O(12, 5.75),
        frames: `0%{transform:${T(0, -2)};opacity:0}14%,32%{transform:none;opacity:1}55%,100%{transform:${T(0, 7)} scale(.55);opacity:0}`,
      },
    ],
  },

  // A magnifier reads across the lines of a saved page.
  index_read: {
    dur: 3,
    still: 0,
    layers: [
      {
        draw: `<path d="M6 3h8l4 4v14H6z"/><path d="M14 3v4h4"/><path d="M8.5 11h7M8.5 14h7M8.5 17h4" stroke-width="1.6"/>`,
      },
      {
        draw: `<circle cx="15" cy="15" r="3.3"/><path d="M17.4 17.4l3 3"/>`,
        ease: "ease-in-out",
        frames: `0%{transform:${T(-5, -4)}}22%{transform:${T(-1, -4)}}30%{transform:${T(-5, -1)}}52%{transform:${T(-1, -1)}}60%{transform:${T(-5, 2)}}78%{transform:${T(-2.5, 2)}}100%{transform:${T(-5, -4)}}`,
      },
    ],
  },

  // An arrow slides out of an open bracket, like signing out.
  exit_scrape_mode: {
    dur: 2.4,
    still: 0.3,
    layers: [
      { draw: `<path d="M10 4H6.5A2.5 2.5 0 0 0 4 6.5v11A2.5 2.5 0 0 0 6.5 20H10"/>` },
      {
        draw: `<path d="M9.5 12h10M15.5 8l4 4-4 4"/>`,
        frames: `0%{transform:${T(-3)};opacity:0}20%,45%{transform:none;opacity:1}65%,100%{transform:${T(3)};opacity:0}`,
      },
    ],
  },

  // The wheel of a mouse rolls down again and again.
  scroll: {
    dur: 1.6,
    still: 0.15,
    layers: [
      { draw: `<rect x="7" y="3" width="10" height="18" rx="5"/>` },
      {
        draw: `<path d="M12 7v2.5"/>`,
        frames: `0%{transform:none;opacity:0}15%{transform:none;opacity:1}65%,100%{transform:${T(0, 3.5)};opacity:0}`,
      },
    ],
  },

  // A clock with a fast minute hand and a slow hour hand.
  wait: {
    dur: 2.4,
    still: 0,
    layers: [
      {
        draw: `<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="1" fill="currentColor" stroke="none"/>`,
      },
      {
        draw: `<path d="M12 12V6.5"/>`,
        ease: "linear",
        frames: `0%{transform:rotate(0deg)}100%{transform:rotate(360deg)}`,
      },
      {
        draw: `<path d="M12 12h3.5"/>`,
        ease: "linear",
        dur: 28.8,
        frames: `0%{transform:rotate(0deg)}100%{transform:rotate(360deg)}`,
      },
    ],
  },

  // A pencil writes three lines on a notepad.
  scratchpad: {
    dur: 3.2,
    still: 0.8,
    layers: [
      {
        draw: `<rect x="3.5" y="4" width="13" height="17" rx="2"/><path d="M7 2.5v3M10 2.5v3M13 2.5v3"/>`,
      },
      {
        draw: `<path d="M6.5 10h7"/>`,
        origin: O(6.5, 10),
        frames: `0%,5%{transform:scaleX(0);opacity:1}25%,85%{transform:scaleX(1);opacity:1}95%,100%{transform:scaleX(1);opacity:0}`,
      },
      {
        draw: `<path d="M6.5 13.5h7"/>`,
        origin: O(6.5, 13.5),
        frames: `0%,30%{transform:scaleX(0);opacity:1}50%,85%{transform:scaleX(1);opacity:1}95%,100%{transform:scaleX(1);opacity:0}`,
      },
      {
        draw: `<path d="M6.5 17h4.5"/>`,
        origin: O(6.5, 17),
        frames: `0%,55%{transform:scaleX(0);opacity:1}70%,85%{transform:scaleX(1);opacity:1}95%,100%{transform:scaleX(1);opacity:0}`,
      },
      {
        draw: `<path d="M7 9.3l.8-2.4 4.8-4.8 1.6 1.6-4.8 4.8z" style="fill:var(--ti-bg, #fff)" stroke-width="1.6"/>`,
        frames: `0%,5%{transform:none}25%{transform:${T(7)}}30%{transform:${T(0, 3.5)}}50%{transform:${T(7, 3.5)}}55%{transform:${T(0, 7)}}70%,85%{transform:${T(4.5, 7)}}100%{transform:none}`,
      },
    ],
  },

  // A sparkle pulses while two small sparkles twinkle around it.
  skills: {
    dur: 2.6,
    still: 0.4,
    layers: [
      {
        draw: `<path d="${sparkle(10, 13, 7)}" fill="currentColor" stroke-width="1"/>`,
        origin: O(10, 13),
        frames: `0%,36%,100%{transform:scale(1) rotate(0deg)}18%{transform:scale(1.15) rotate(20deg)}`,
      },
      {
        draw: `<path d="${sparkle(18.5, 5.5, 3)}" fill="currentColor" stroke-width="1"/>`,
        origin: O(18.5, 5.5),
        frames: `0%,20%{transform:scale(0);opacity:0}35%{transform:scale(1.1);opacity:1}55%,100%{transform:scale(0);opacity:0}`,
      },
      {
        draw: `<path d="${sparkle(18.5, 19, 2.4)}" fill="currentColor" stroke-width="1"/>`,
        origin: O(18.5, 19),
        frames: `0%,50%{transform:scale(0);opacity:0}65%{transform:scale(1.1);opacity:1}85%,100%{transform:scale(0);opacity:0}`,
      },
    ],
  },

  // A selection dot moves down through three options.
  user_choice: {
    dur: 3,
    still: 0.1,
    layers: [
      {
        draw: `<circle cx="6" cy="6" r="2.4"/><circle cx="6" cy="12" r="2.4"/><circle cx="6" cy="18" r="2.4"/><path d="M11 6h9M11 12h7M11 18h8"/>`,
      },
      {
        draw: `<circle cx="6" cy="6" r="1.1" fill="currentColor" stroke="none"/>`,
        frames: `0%,22%{transform:none}33%,55%{transform:${T(0, 6)}}66%,88%{transform:${T(0, 12)}}100%{transform:none}`,
      },
    ],
  },

  // Three dots bounce in turn inside a speech bubble, waiting for the user's reply.
  ask_user: {
    dur: 1.8,
    still: 0.15,
    layers: [
      {
        draw: `<path d="M6.5 3h11A2.5 2.5 0 0 1 20 5.5v8a2.5 2.5 0 0 1-2.5 2.5H11l-4 4v-4h-.5A2.5 2.5 0 0 1 4 13.5v-8A2.5 2.5 0 0 1 6.5 3z"/>`,
      },
      ...[8.5, 12, 15.5].map((cx, i) => ({
        draw: `<circle cx="${cx}" cy="9.5" r="1.35" fill="currentColor" stroke="none"/>`,
        ease: "ease-in-out",
        frames: `0%,${i * 14}%{transform:none;opacity:.4}${i * 14 + 14}%{transform:${T(0, -1.6)};opacity:1}${i * 14 + 28}%,100%{transform:none;opacity:.4}`,
      })),
    ],
  },

  // A circle appears and a tick pops into it.
  done: {
    dur: 2.6,
    still: 0.6,
    layers: [
      {
        draw: `<circle cx="12" cy="12" r="9"/>`,
        frames: `0%{transform:scale(.6);opacity:0}15%{transform:scale(1.06);opacity:1}22%,80%{transform:scale(1);opacity:1}92%,100%{transform:scale(.9);opacity:0}`,
      },
      {
        draw: `<path d="M8 12.3l2.8 2.8 5.4-5.5"/>`,
        frames: `0%,14%{transform:scale(0);opacity:0}28%{transform:scale(1.2);opacity:1}34%,80%{transform:scale(1);opacity:1}92%,100%{transform:scale(.9);opacity:0}`,
      },
    ],
  },
};

// A click at a point of the screenshot is a click.
TOOL_ICON_DEFS.ground_click = TOOL_ICON_DEFS.click;

const TOOL_ICON_BASE_CSS =
  ".ti{position:relative;display:inline-block;flex-shrink:0}" +
  ".ti>span{position:absolute;inset:0;display:block}" +
  ".ti>span>svg{display:block;width:100%;height:100%;overflow:visible}" +
  ".ti[data-paused]>span{animation-play-state:paused}";

const toolIconCssCache = new Map();

// Only the CSS for the icon being shown is added to the page.
function toolIconCss(name) {
  const cached = toolIconCssCache.get(name);
  if (cached) return cached;
  const def = TOOL_ICON_DEFS[name];
  let css = TOOL_ICON_BASE_CSS;
  def.layers.forEach((layer, i) => {
    if (!layer.frames) return;
    const cls = `ti-${name}-${i}`;
    const dur = layer.dur ?? def.dur;
    css +=
      `.${cls}{animation:${cls} ${dur}s ${layer.ease ?? "ease"} infinite;transform-origin:${layer.origin ?? "50% 50%"};will-change:transform,opacity}` +
      `@keyframes ${cls}{${layer.frames}}` +
      `@media (prefers-reduced-motion:reduce){.${cls}{animation-play-state:paused;animation-delay:-${(dur * def.still).toFixed(3)}s}}`;
  });
  toolIconCssCache.set(name, css);
  return css;
}

/* ------------------------------------------------------------------ */
/* Status text                                                         */
/* ------------------------------------------------------------------ */

// Timing of one line: slide in, shimmer twice, short hold, then the next line.
const ENTER_MS = 450;
const SHINE_MS = 1000;
const HOLD_MS = 350;
const LINE_MS = ENTER_MS + 2 * SHINE_MS + HOLD_MS;

const STATUS_CSS = `
.status-text{position:relative;display:inline-grid;overflow:hidden;line-height:1.4;white-space:nowrap;vertical-align:middle}
.status-text>*{grid-area:1/1;justify-self:start}
.status-size{height:0;visibility:hidden}
.status-line{position:relative;overflow:hidden;will-change:transform}
.status-in{animation:status-in ${ENTER_MS}ms cubic-bezier(.3,.7,.3,1) both}
.status-out{animation:status-out ${ENTER_MS}ms cubic-bezier(.3,.7,.3,1) both}
.status-shine{position:absolute;inset:0;background:linear-gradient(90deg,transparent 15%,var(--status-bg,#fff) 50%,transparent 85%);opacity:.75;transform:translateX(-100%);will-change:transform;animation:status-shine ${SHINE_MS}ms ease-in-out ${ENTER_MS}ms 2 both}
@keyframes status-in{from{transform:translateY(100%);opacity:0}to{transform:none;opacity:1}}
@keyframes status-out{from{transform:none;opacity:1}to{transform:translateY(-100%);opacity:0}}
@keyframes status-shine{from{transform:translateX(-100%)}to{transform:translateX(100%)}}
@media (prefers-reduced-motion:reduce){.status-in{animation:none}.status-out,.status-shine{display:none}}
`;

/* ------------------------------------------------------------------ */
/* Lines                                                               */
/* ------------------------------------------------------------------ */

const LOADING_LINES = [
  "Loading",
  "Getting things ready",
  "Fetching your data",
  "Connecting",
  "Syncing files",
  "Preparing workspace",
  "Loading resources",
  "Downloading updates",
  "Setting things up",
  "Warming up",
  "Opening project",
  "Gathering files",
  "Checking connection",
  "Loading settings",
  "Unpacking assets",
  "Starting services",
  "Building the view",
  "Restoring session",
  "Almost there",
  "Finishing up",
];

const THINKING_LINES = [
  "Thinking",
  "Reading the request",
  "Working it out",
  "Considering options",
  "Connecting the dots",
  "Weighing the details",
  "Planning next steps",
  "Reasoning through it",
  "Looking for patterns",
  "Checking the logic",
  "Exploring ideas",
  "Breaking it down",
  "Comparing approaches",
  "Piecing it together",
  "Thinking it over",
  "Double checking",
  "Refining the plan",
  "Drafting an answer",
  "Pondering",
  "Almost got it",
];

const TODO_LIST_LINES = [
  "Creating your list",
  "Adding tasks",
  "Writing the first task",
  "Breaking work into steps",
  "Listing what needs doing",
  "Setting up your todos",
  "Organising tasks",
  "Adding the next item",
  "Sorting by priority",
  "Grouping related tasks",
  "Planning the steps",
  "Capturing every task",
  "Building your checklist",
  "Putting tasks in order",
  "Adding details",
  "Mapping out the work",
  "Drafting the plan",
  "Lining up next steps",
  "Almost done listing",
  "List ready soon",
];

const UPDATE_TODO_LINES = [
  "Updating your list",
  "Checking off tasks",
  "Marking a task done",
  "Updating progress",
  "Moving to the next task",
  "Saving changes",
  "Refreshing status",
  "Ticking off items",
  "Updating priorities",
  "Syncing your list",
  "Recording progress",
  "Marking in progress",
  "Updating due dates",
  "Reviewing what is done",
  "Adjusting the plan",
  "Keeping things current",
  "Updating task details",
  "Tracking progress",
  "Almost up to date",
  "List updated soon",
];

const REWRITE_TODO_LINES = [
  "Rewriting your list",
  "Rephrasing tasks",
  "Reworking the plan",
  "Tidying up tasks",
  "Clarifying each step",
  "Rewriting task names",
  "Merging similar tasks",
  "Splitting big tasks",
  "Reordering the list",
  "Sharpening the wording",
  "Cleaning up duplicates",
  "Restructuring steps",
  "Making tasks clearer",
  "Rewriting priorities",
  "Polishing the list",
  "Simplifying tasks",
  "Fixing the wording",
  "Rebuilding the order",
  "Almost rewritten",
  "Fresh list soon",
];

// 20 lines for each browser tool icon.
const TOOL_LINES = {
  new_tab: [
    "Opening a new tab", "Starting a fresh tab", "Creating a new tab", "Launching the page",
    "Loading the new tab", "Getting the tab ready", "Opening the link", "Setting up a blank tab",
    "Preparing the browser", "Spinning up a tab", "Loading the address", "Waiting for the page",
    "Connecting to the site", "Rendering the page", "Fetching the page", "Bringing the tab up",
    "Adding a tab", "Tab almost ready", "Page is opening", "New tab ready soon",
  ],
  switch_tab: [
    "Switching tabs", "Jumping to another tab", "Moving to the tab", "Bringing the tab forward",
    "Changing the active tab", "Focusing the tab", "Finding the right tab", "Swapping to the tab",
    "Opening the other tab", "Switching context", "Looking at the tab", "Selecting the tab",
    "Moving between pages", "Bringing it into view", "Reading the tab", "Checking the tab",
    "Activating the tab", "Picking up there", "Almost switched", "Tab in focus soon",
  ],
  close_tab: [
    "Closing the tab", "Tidying up tabs", "Shutting the page", "Closing what is done",
    "Removing the tab", "Clearing the tab", "Wrapping up the page", "Closing it out",
    "Freeing up the browser", "Ending the tab", "Leaving the page", "Cleaning up",
    "Closing the window", "Dropping the tab", "Moving on from the page", "Closing extra tabs",
    "Keeping things tidy", "Releasing the tab", "Almost closed", "Tab closed soon",
  ],
  update_tab: [
    "Updating the tab", "Changing the address", "Loading a new address", "Going to the new page",
    "Updating the URL", "Pointing the tab elsewhere", "Opening the new address", "Replacing the page",
    "Redirecting the tab", "Loading the link", "Changing the page", "Heading to the address",
    "Following the link", "Refreshing with a new URL", "Navigating the tab", "Fetching the new page",
    "Loading the content", "Rendering the update", "Almost there", "Tab updated soon",
  ],
  navigate_tab: [
    "Navigating", "Reloading the page", "Going back", "Going forward",
    "Refreshing the page", "Moving through history", "Loading the page again", "Returning to the last page",
    "Stepping forward", "Retrying the page", "Fetching it fresh", "Reloading content",
    "Following history", "Getting the page back", "Rechecking the page", "Waiting for the reload",
    "Rebuilding the page", "Loading the latest version", "Almost loaded", "Page back soon",
  ],
  click: [
    "Clicking", "Pressing the button", "Clicking the link", "Selecting the element",
    "Tapping the target", "Clicking to continue", "Opening the menu", "Choosing the option",
    "Hitting the button", "Activating the control", "Clicking through", "Pressing it",
    "Following the link", "Confirming the click", "Clicking the item", "Making the selection",
    "Tapping it", "Clicking once more", "Waiting for a response", "Click sent",
  ],
  hold_click: [
    "Holding the click", "Pressing and holding", "Keeping it pressed", "Long pressing",
    "Holding the button", "Holding steady", "Pressing down", "Waiting while held",
    "Keeping the press", "Holding for a moment", "Long press in progress", "Holding the element",
    "Maintaining the press", "Holding it down", "Pressing a bit longer", "Still holding",
    "Counting the hold", "Almost released", "Releasing soon", "Hold complete soon",
  ],
  ground_drag: [
    "Dragging", "Grabbing the item", "Holding on to it", "Carrying it over",
    "Moving it into place", "Dragging to the spot", "Picking it up", "Sliding it across",
    "Pulling it along", "Taking it there", "Moving it over", "Lining up the drop",
    "Keeping hold of it", "Setting it down", "Dropping it there", "Shifting it across",
    "Letting go", "Finding its place", "Almost in place", "Drop done soon",
  ],
  input: [
    "Typing", "Filling in the field", "Entering text", "Writing the value",
    "Typing your text", "Filling the form", "Adding the details", "Entering the search",
    "Typing it out", "Completing the field", "Inputting data", "Writing in the box",
    "Updating the field", "Entering the value", "Typing carefully", "Filling the blanks",
    "Checking the text", "Pressing enter", "Almost typed", "Field filled soon",
  ],
  vault: [
    "Opening the vault", "Fetching saved details", "Filling securely", "Unlocking credentials",
    "Using a saved login", "Entering it securely", "Keeping secrets safe", "Retrieving the password",
    "Filling the login", "Loading secure data", "Checking the vault", "Applying saved details",
    "Signing in securely", "Protecting your data", "Handling it privately", "Matching the account",
    "Filling hidden fields", "Locking it back", "Almost signed in", "Secure fill soon",
  ],
  keyboard: [
    "Pressing keys", "Using the keyboard", "Sending a shortcut", "Typing a key",
    "Pressing enter", "Hitting escape", "Pressing tab", "Running a shortcut",
    "Sending keystrokes", "Using arrow keys", "Pressing the combo", "Tapping a key",
    "Triggering the shortcut", "Selecting with keys", "Moving with the keyboard", "Pressing space",
    "Sending the command", "Key pressed", "Waiting for the page", "Keys sent soon",
  ],
  dialog: [
    "Handling the dialog", "Reading the popup", "Answering the prompt", "Accepting the dialog",
    "Dismissing the popup", "Confirming the alert", "Responding to the page", "Closing the dialog",
    "Checking the message", "Choosing a response", "Clearing the popup", "Handling the alert",
    "Filling the prompt", "Pressing OK", "Getting past the popup", "Reviewing the dialog",
    "Replying to the prompt", "Dealing with the modal", "Almost cleared", "Dialog handled soon",
  ],
  run_script: [
    "Running a script", "Executing code", "Running the action", "Evaluating on the page",
    "Running JavaScript", "Processing the page", "Executing the step", "Reading the result",
    "Applying the script", "Working on the page", "Running the check", "Collecting the output",
    "Computing values", "Running in the page", "Calling the function", "Checking the output",
    "Executing safely", "Gathering results", "Almost finished", "Script done soon",
  ],
  more: [
    "Loading more", "Getting more of the page", "Fetching more items", "Expanding the view",
    "Reading further", "Showing more", "Pulling more content", "Looking deeper",
    "Loading the next part", "Opening more details", "Revealing more", "Gathering more elements",
    "Going further down", "Fetching the rest", "Getting the next batch", "Loading extra content",
    "Seeing what is next", "Collecting more", "Almost loaded", "More coming soon",
  ],
  index: [
    "Indexing the page", "Saving what was found", "Recording the content", "Storing the details",
    "Building the index", "Adding to the index", "Cataloguing the page", "Saving the results",
    "Capturing the data", "Filing the content", "Noting key details", "Organising the findings",
    "Logging the page", "Keeping a record", "Updating the index", "Saving for later",
    "Tagging the content", "Structuring the data", "Almost indexed", "Saved soon",
  ],
  index_read: [
    "Reading the index", "Looking up saved data", "Checking the records", "Finding the entry",
    "Reading saved content", "Searching the index", "Opening the record", "Reviewing what was saved",
    "Pulling up the details", "Scanning the entries", "Recalling the findings", "Reading the notes",
    "Fetching the entry", "Going through the data", "Matching the entry", "Checking past results",
    "Reading it back", "Looking it over", "Almost found", "Entry ready soon",
  ],
  exit_scrape_mode: [
    "Leaving scrape mode", "Wrapping up scraping", "Finishing the scrape", "Switching back",
    "Exiting scrape mode", "Saving the scrape", "Returning to browsing", "Closing the scraper",
    "Stepping out", "Ending collection", "Back to normal mode", "Finalising the data",
    "Leaving data mode", "Wrapping things up", "Packing up results", "Heading back",
    "Done collecting", "Switching modes", "Almost out", "Back soon",
  ],
  scroll: [
    "Scrolling", "Scrolling down", "Scrolling up", "Moving through the page",
    "Looking further down", "Scanning the page", "Scrolling to the section", "Bringing it into view",
    "Reading while scrolling", "Following the page", "Scrolling the list", "Finding the spot",
    "Moving the view", "Scrolling the panel", "Searching the page", "Getting to the bottom",
    "Getting back to the top", "Scrolling a bit more", "Almost there", "In view soon",
  ],
  wait: [
    "Waiting", "Giving it a moment", "Waiting for the page", "Letting it load",
    "Pausing briefly", "Waiting for changes", "Holding on", "Waiting for a response",
    "Letting things settle", "Waiting for the content", "Taking a short pause", "Waiting for the update",
    "Giving the site time", "Waiting patiently", "Watching for changes", "Letting the page finish",
    "Waiting for animations", "Allowing time", "Almost done waiting", "Back in a moment",
  ],
  scratchpad: [
    "Taking notes", "Writing it down", "Jotting down details", "Noting what matters",
    "Keeping track", "Writing a quick note", "Saving the notes", "Recording progress",
    "Noting the findings", "Thinking on paper", "Updating the notes", "Writing down the plan",
    "Capturing ideas", "Keeping notes", "Writing a reminder", "Logging the details",
    "Making a note", "Summarising so far", "Almost noted", "Notes saved soon",
  ],
  skills: [
    "Loading a skill", "Getting the right skill", "Reading the skill", "Learning the steps",
    "Preparing the skill", "Loading instructions", "Picking up a skill", "Gearing up",
    "Reviewing the guide", "Loading know-how", "Opening the playbook", "Checking the skill",
    "Bringing in expertise", "Studying the method", "Getting equipped", "Loading the toolkit",
    "Following the guide", "Setting up the skill", "Almost ready", "Skill loaded soon",
  ],
  user_choice: [
    "Waiting for your choice", "Showing your options", "Choose an option", "Laying out the options",
    "Waiting for a pick", "Presenting choices", "Which one works for you", "Your pick decides",
    "Comparing the options", "Waiting on your decision", "Pick what suits you", "Options are ready",
    "Your call", "Ready when you are", "Choose to continue", "Awaiting your selection",
    "Holding for your choice", "Select an option", "Take your time", "Waiting for you",
  ],
  ask_user: [
    "Asking you a question", "Need your input", "Waiting for your reply", "Checking with you",
    "Asking for details", "Waiting for your answer", "Need a quick answer", "Asking to confirm",
    "Checking before continuing", "Your input needed", "Waiting on you", "Asking for clarity",
    "Need more information", "Checking a detail", "Asking what you prefer", "Waiting for a response",
    "Over to you", "Ready for your reply", "Take your time", "Waiting for you",
  ],
  done: [
    "Done", "All finished", "Task complete", "Wrapped up",
    "Everything is done", "Finished successfully", "Work complete", "All set",
    "That is done", "Completed", "Finished up", "Task finished",
    "All done here", "Job done", "Complete", "Done and dusted",
    "Ready for you", "Finished the task", "All wrapped up", "Done for now",
  ],
};

/* ------------------------------------------------------------------ */
/* The page: what the file's React components render, as plain DOM    */
/* ------------------------------------------------------------------ */

// Every line, by tool name, and the two states' that are not tools (`waiting`, `thinking`).
const LINES = { ...TOOL_LINES, ground_click: TOOL_LINES.click, todo_list: TODO_LIST_LINES, update_todo: UPDATE_TODO_LINES, rewrite_todo: REWRITE_TODO_LINES, waiting: LOADING_LINES, thinking: THINKING_LINES };
const TODO_KIND = { todo_list: "list", update_todo: "update", rewrite_todo: "rewrite" };

// One <style> for every part's CSS, each part's the first time it is used.
let sheet = null;
const added = new Set();
function addCss(key, css) {
  if (added.has(key)) return;
  added.add(key);
  if (!sheet) sheet = document.head.appendChild(document.createElement("style"));
  sheet.append(css);
}

// ToolIcon, hidden from screen readers (the line beside it says the same).
const SVG = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">';
function toolIcon(name, size) {
  addCss("ti", TOOL_ICON_BASE_CSS);
  addCss(name, toolIconCss(name).slice(TOOL_ICON_BASE_CSS.length));
  const el = document.createElement("span");
  el.setAttribute("aria-hidden", "true");
  el.className = "ti";
  el.dataset.toolAnimation = name;
  el.setAttribute("style", `width:${size}px;height:${size}px;color:${GREY};--ti-bg:${WHITE}`);
  el.innerHTML = TOOL_ICON_DEFS[name].layers.map((layer, i) => `<span${layer.frames ? ` class="ti-${name}-${i}"` : ""}>${SVG}${layer.draw}</svg></span>`).join("");
  return el;
}

// TodoIcon, the same way.
function todoIcon(kind, size) {
  addCss("todo", TODO_CSS);
  const el = document.createElement("span");
  el.setAttribute("aria-hidden", "true");
  el.className = `todo todo-${kind}`;
  el.dataset.toolAnimation = TODO_KEYS[kind];
  el.setAttribute("style", `font-size:${size / 10}px;color:${GREY};--todo-bg:${WHITE}`);
  el.innerHTML = TODO_ROW_Y.map((y, r) =>
    `<i class="todo-box r${r}" style="top:${y - 1.2}em"></i>` +
    (kind === "update" ? `<i class="todo-fill r${r}" style="top:${y - 1.2}em"></i><i class="todo-tick r${r}" style="top:${y - 0.8}em"></i>` : "") +
    `<i class="todo-line r${r}" style="top:${y - 0.45}em;width:${TODO_LINE_W[r]}em"></i>` +
    (kind === "rewrite" ? `<i class="todo-caret r${r}" style="top:${y - 1}em"></i>` : "")).join("");
  return el;
}

// Waiting, the same way: four arms of two caps and a bar each, the CSS moving them.
function waiting(size = 40, color = GREY, speed = 2) {
  addCss("waiting", WAITING_CSS);
  const el = document.createElement("span");
  el.setAttribute("aria-hidden", "true");
  el.className = "waiting";
  el.setAttribute("style", `font-size:${size / 2.5}px;color:${color};--waiting-speed:${speed}s`);
  el.innerHTML = '<span class="waiting-arm"><i></i><i></i><i></i></span>'.repeat(4);
  return el;
}

// BreathingOrb, the same way: one small canvas, capped at 30 fps, still while off the
// screen. What React's effect does runs at once; its clean-up runs when the orb has left
// the page (the next frame finds it gone).
function breathingOrb(size = 96, color = GREY, speed = 1, fps = 30) {
  const cv = document.createElement("canvas");
  cv.setAttribute("role", "img");
  cv.setAttribute("aria-hidden", "true");
  cv.setAttribute("style", `width:${size}px;height:${size}px;display:block;flex-shrink:0`);
  const ctx = cv.getContext("2d");
  if (!ctx) return cv;

  const g = orbGeometry(pickPreset(size));
  const dpr = Math.min(window.devicePixelRatio || 1, 3);
  cv.width = Math.round(size * dpr);
  cv.height = Math.round(size * dpr);
  const k = (size * dpr) / g.D;

  const draw = (t) => {
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, cv.width, cv.height);
    ctx.setTransform(k, 0, 0, k, 0, 0);
    ctx.fillStyle = color;
    for (let j = 0; j < g.n; j++) {
      const i = g.order[j];
      const a = g.ang[i];
      const wob =
        (0.16 * Math.sin(a * 3 - t * 1.7 + g.lane[i] * 0.22) +
          0.07 * Math.sin(a * 5 + t * 1.1)) *
        g.wobMul;
      const rr = g.baseR * (1 + wob);
      const depth = ((rr * g.pz[i]) / g.R + 1) / 2;
      ctx.globalAlpha = 0.4 + 0.6 * depth;
      ctx.beginPath();
      ctx.arc(
        g.C + rr * g.ux[i],
        g.C - rr * g.py[i],
        Math.max(0.3, (g.rBase + g.rDepth * depth) * (1 - 0.25 * g.edge[i]) * g.rs),
        0,
        TAU
      );
      ctx.fill();
    }
    ctx.globalAlpha = 1;
  };

  const clock = (ms) => (ms / 1000) * g.speed * speed;
  const reduced =
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  // always draw one frame so the orb is never blank
  draw(reduced ? REDUCED_MOTION_T : clock(performance.now()));
  if (reduced) return cv;

  const gap = 1000 / Math.max(1, fps) - 1;
  let raf = 0;
  let last = 0;
  let io = null;
  const stop = () => {
    cancelAnimationFrame(raf);
    raf = 0;
  };
  const loop = (ms) => {
    if (!cv.isConnected) {
      stop();
      if (io) io.disconnect();
      return;
    }
    raf = requestAnimationFrame(loop);
    if (ms - last < gap) return;
    last = ms;
    draw(clock(ms));
  };
  const start = () => {
    if (!raf) raf = requestAnimationFrame(loop);
  };

  // only animate while the orb is on screen (hidden tabs pause on their own)
  if (typeof IntersectionObserver === "function") {
    io = new IntersectionObserver((entries) => {
      if (entries[entries.length - 1].isIntersecting) start();
      else stop();
    });
    io.observe(cv);
  } else {
    start();
  }
  return cv;
}

// Whether a tool (by its name) has an icon and lines; `waiting` and `thinking` too.
const has = (name) => Object.prototype.hasOwnProperty.call(LINES, name);

// A tool's icon, `size` px square (for `waiting`, the Waiting loader; for `thinking`, the
// breathing orb); null for a tool it does not know.
function icon(name, size = 32) {
  if (!has(name)) return null;
  if (name === "waiting") return waiting(size);
  if (name === "thinking") return breathingOrb(size);
  return TODO_KIND[name] ? todoIcon(TODO_KIND[name], size) : toolIcon(name, size);
}

// One of a tool's lines at random, never `not` (the line shown last) when it has others.
function line(name, not) {
  const list = has(name) ? LINES[name] : [];
  if (!list.length) return "";
  let i = Math.floor(Math.random() * list.length);
  if (list[i] === not && list.length > 1) i = (i + 1 + Math.floor(Math.random() * (list.length - 1))) % list.length;
  return list[i];
}

// A line as StatusText shows it, for a `.status-text` box: it slides up in, then the
// shine runs over it twice. statusOut slides it up and out (gone after ENTER_MS).
function statusLine(words) {
  addCss("status", STATUS_CSS);
  const el = document.createElement("span");
  el.className = "status-line status-in";
  el.textContent = words;
  el.append(Object.assign(document.createElement("i"), { className: "status-shine" }));
  return el;
}
function statusOut(el) {
  el.querySelector(".status-shine")?.remove();
  el.classList.replace("status-in", "status-out");
}
// The shine again over a line that stays (LINE_MS apart, as the file's lines come).
function shine(el) {
  el.querySelector(".status-shine")?.remove();
  el.append(Object.assign(document.createElement("i"), { className: "status-shine" }));
}

return { LINES, ENTER_MS, LINE_MS, has, icon, line, statusLine, statusOut, shine };
})();
