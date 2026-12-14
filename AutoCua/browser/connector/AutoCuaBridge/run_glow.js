// The run glow around the chat box, as the desktop app's (ui/chat_input/chat_input.tsx
// PairBeam; owner, 2026-12-14: "same outside the chatbox"): while a task runs (the box's
// agent-active, sidepanel.js lockBox till restoreIdle; it also goes while a question waits
// for your answer), a soft colourful glow pulses outside the strip and the chat box, as one.
// It is border-beam's pulse-outside glow, colorful, in its light theme, 1.96 s a pulse, at
// the app's run strength, 0.6. The library is a React component and the panel has no React:
// run_glow.css is the CSS it makes for these settings, and this is what the component does
// at run time, as it does it (border-beam 1.4.1):
//   - on and off: data-active fades the glow in over 0.6 s, data-fading out over 0.5 s; a
//     task that starts while it fades out waits for the fade, then fades it in again;
//   - its size: the glow is drawn for a 350 x 140 px box and scaled to the stack's
//     (--pulse-glow-sx / -sy, each kept within 0.35 to 4);
//   - its movement: 17 numbers that swing between two values on their own periods (the
//     glow's patches stretch and drift), set about 30 times a second while it shows, and
//     its colours turning a whole circle every 14 s. Not with reduced motion, as the
//     library (its CSS then keeps the glow unseen).
// The markup is the library's: the root ([data-beam="run"], sidepanel.html .run-beam)
// around the stack (the strip and the box) and its bloom.
//
// border-beam, MIT License
// Copyright (c) 2026 Jakub Antalik
// Permission is hereby granted, free of charge, to any person obtaining a copy of this
// software and associated documentation files (the "Software"), to deal in the Software
// without restriction, including without limitation the rights to use, copy, modify,
// merge, publish, distribute, sublicense, and/or sell copies of the Software, and to
// permit persons to whom the Software is furnished to do so, subject to the following
// conditions: The above copyright notice and this permission notice shall be included in
// all copies or substantial portions of the Software. THE SOFTWARE IS PROVIDED "AS IS",
// WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
// WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN
// NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
// IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
(() => {
  "use strict";

  const ID = "run";
  const DURATION = 1.96;
  const RUN_GLOW = 0.6;
  const root = document.querySelector(`[data-beam="${ID}"]`);
  const form = document.getElementById("composer");
  const stack = root && root.firstElementChild;
  if (!root || !form || !stack) return;
  root.style.setProperty("--beam-strength", String(RUN_GLOW));

  // Its size: the stack's, against the 350 x 140 the glow is drawn for.
  const fit = () => {
    const r = stack.getBoundingClientRect();
    if (!r.width || !r.height) return;
    const keep = (v) => +Math.max(0.35, Math.min(4, v)).toFixed(3);
    root.style.setProperty("--pulse-glow-sx", String(keep(r.width / 350)));
    root.style.setProperty("--pulse-glow-sy", String(keep(r.height / 140)));
  };
  fit();
  if (window.ResizeObserver) new ResizeObserver(fit).observe(stack);

  // Its movement: the library's numbers for pulse-outside in the light theme, for this
  // pulse (a 2.3 s pulse is 1): sp how far the patches stretch, dr how far they drift
  // (px), op how far the corners dim, gh how far the patches grow in height, and the
  // periods (s) of the drift (bs), the stretch (ss) and the growth (ghs).
  const k = DURATION / 2.3;
  const sp = 0.36, dr = 19, op = 0, gh = 0.58, bs = 3.7 * k, ss = 4.6 * k, ghs = 3.8 * k;
  const HUE_PERIOD = 14;
  // [property, from, to, period (s), delay (s), unit]
  const swings = [
    ["bw1", 1 - sp, 1 + sp * 1.1, ss * 0.9, 0, ""],
    ["bh1", 1 + sp * 0.9, 1 - sp * 0.85, ss * 1.26, 0, ""],
    ["bx1", -dr, dr * 0.9, bs * 1.6, 0, "px"],
    ["by1", dr * 0.55, -dr * 0.7, bs * 1.6, 0, "px"],
    ["bw2", 1 + sp, 1 - sp * 0.85, ss * 1.1, 0, ""],
    ["bh2", 1 - sp * 0.8, 1 + sp * 1.05, ss * 0.81, 0, ""],
    ["bx2", dr * 0.8, -dr * 0.9, bs * 1.88, 0, "px"],
    ["by2", -dr, dr * 0.65, bs * 1.88, 0, "px"],
    ["bw3", 1 - sp * 0.6, 1 + sp * 1.15, ss * 0.98, 0, ""],
    ["bh3", 1 + sp * 0.75, 1 - sp, ss * 1.4, 0, ""],
    ["bx3", -dr * 0.6, dr, bs * 1.45, 0, "px"],
    ["by3", -dr * 0.85, dr * 0.45, bs * 1.45, 0, "px"],
    ["bgh", 1 - gh, 1 + gh, ghs, 0, ""],
    ["bop-tl", 1 - op, 1, bs, 0, ""],
    ["bop-tr", 1 - op, 1, bs * 1.32, bs * 0.28, ""],
    ["bop-bl", 1 - op, 1, bs * 0.84, bs * 0.55, ""],
    ["bop-br", 1 - op, 1, bs * 1.58, bs * 0.83, ""],
  ].map(([name, a, b, period, delay, unit]) => ({ prop: `--${name}-${ID}`, a, b, period, delay, unit }));
  const STEP = 1000 / 30 - 2;                        // about 30 times a second
  const ease = (x) => (1 - Math.cos(Math.PI * 2 * x)) / 2;
  let raf = null, last = 0;
  const frame = (now) => {
    raf = requestAnimationFrame(frame);
    if (now - last < STEP) return;
    last = now;
    const s = now / 1000;
    for (const w of swings) {
      const v = w.a + (w.b - w.a) * ease((s - w.delay) / w.period);
      root.style.setProperty(w.prop, w.unit === "px" ? `${v.toFixed(2)}px` : v.toFixed(4));
    }
    root.style.setProperty(`--beam-hue-${ID}`, `${((s / HUE_PERIOD) % 1 * 360).toFixed(2)}deg`);
  };
  const move = (on) => {
    if (on && raf === null) {
      if (window.matchMedia && matchMedia("(prefers-reduced-motion: reduce)").matches) return;
      last = 0;
      raf = requestAnimationFrame(frame);
    } else if (!on && raf !== null) {
      cancelAnimationFrame(raf);
      raf = null;
    }
  };

  // On and off, with the box's agent-active.
  let active = false, fading = false;
  const paint = () => {
    root.toggleAttribute("data-active", active && !fading);
    root.toggleAttribute("data-fading", fading);
    move(active || fading);
  };
  const follow = () => {
    const on = form.classList.contains("agent-active");
    if (on && !active && !fading) active = true;
    else if (!on && active && !fading) fading = true;
    paint();
  };
  root.addEventListener("animationend", (e) => {
    if (e.target !== root || !e.animationName.includes("fade-out")) return;
    active = false;
    fading = false;
    follow();
  });
  new MutationObserver(follow).observe(form, { attributes: true, attributeFilter: ["class"] });
  follow();
})();
