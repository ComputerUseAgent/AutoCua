# Run glow: make it lighter on weak machines (open, for later)

Written 2026-12-09 after a check of the extension's animations. Nothing is broken: it
all works and looks right. This is a list of ways to make the overlay a run puts on web
pages cheaper to draw, so it stays smooth on a weak or battery-powered laptop. Nothing
here has been changed yet.

## What was found

The side panel is light: about 38 KB, about 90 elements, read once in a few ms. The
cost is in the overlay a run draws on web pages (the edge glow, the mouse cursor, the
bubble, the scraping look), in
[glow.css](../../AutoCua/browser/connector/glow/glow.css) and
[glow.js](../../AutoCua/browser/connector/glow/glow.js).

Early numbers from one measuring run on this Mac (normal speed, page idle, not
double-checked). Each is the time the page's main thread is busy per second:

| On the page | Busy per second | Share of one core |
|---|---|---|
| no overlay | about 0 ms | 0% |
| edge glow | about 93 ms | about 9% |
| edge glow, cursor and bubble | about 113 ms | about 11% |
| scraping look | about 122 ms | about 12% |

In one scraping test, Chrome's graphics process also used about half a core.

Why: these animations change things the page has to repaint every frame (blur,
background-position, an animated mask angle, SVG colours, canvases), on the page's own
main thread. Animations that only move or fade things (transform, opacity) run on the
GPU and cost almost nothing, even on a weak machine.

## Ways to make it lighter, with the same look

1. **Scraping look** (the heaviest):
   - The veil's full-screen `backdrop-filter: blur`
     ([glow.css:359](../../AutoCua/browser/connector/glow/glow.css#L359)): use a slightly
     darker solid veil instead.
   - The two full-screen glows turned by an animated `@property` angle
     ([glow.css:330](../../AutoCua/browser/connector/glow/glow.css#L330),
     [391](../../AutoCua/browser/connector/glow/glow.css#L391),
     [403](../../AutoCua/browser/connector/glow/glow.css#L403)): paint the edge glow once,
     and turn a separate conic layer with `transform: rotate` under a fixed ring mask.
   - The "Scraping" label sheen
     ([glow.css:483](../../AutoCua/browser/connector/glow/glow.css#L483)): an opacity
     crossfade instead of moving background-position.
   - The orb and feed canvases, redrawn every frame
     ([glow.js:1125](../../AutoCua/browser/connector/glow/glow.js#L1125)): redraw only when
     new text comes, or at 30 fps.
2. **Edge glow** ([glow.css:50](../../AutoCua/browser/connector/glow/glow.css#L50), waves at
   [66 to 106](../../AutoCua/browser/connector/glow/glow.css#L66)): no live
   `filter: blur(20px)`. Bake the softness into each strip's gradient, move a pre-painted
   soft light with `transform`, and keep the breathing on opacity.
3. **Mouse cursor** ([glow.js:75](../../AutoCua/browser/connector/glow/glow.js#L75)): its
   colours change through SVG `<animate>` forever, with an SVG blur and a drop-shadow on
   top. Use a still gradient, or two pre-coloured arrows crossfaded with opacity, and a
   shadow that is soft already.
4. **Bubble** ([glow.css:276](../../AutoCua/browser/connector/glow/glow.css#L276)): the word
   shimmer moves background-position forever, even while the bubble is hidden. Slide a
   soft white band over the words with `transform` instead, and stop it while hidden.
5. **The every-frame check** ([glow.js:168](../../AutoCua/browser/connector/glow/glow.js#L168),
   started at [1242](../../AutoCua/browser/connector/glow/glow.js#L1242)): a
   requestAnimationFrame loop for the whole run, only to check that the overlay is still
   on the page. Check on each glow or cursor call instead, or with a MutationObserver on
   the child lists of `<html>` and `<body>`.
6. **Optional, fewer tabs:** a run sends the glow to every open tab
   ([tools.js:1628](../../AutoCua/browser/connector/AutoCuaBridge/tools.js#L1628)
   `toolsGlow`). Dressing only the agent's own tabs would spare the rest.
7. **Side panel send orb**
   ([send_button.html:112](../../AutoCua/browser/connector/AutoCuaBridge/send_button.html#L112),
   [190](../../AutoCua/browser/connector/AutoCuaBridge/send_button.html#L190)): its flip
   and eye blink run forever while the panel is open. They are smooth (GPU), but they keep
   Chrome waking 60 to 120 times a second. Play each flip and blink once from a timer, and
   stop when the panel is hidden.

## How to check a change

Measure the page with the CPU slowed 6 times (Chrome DevTools, Performance, CPU: 6x
slowdown, or CDP `Emulation.setCPUThrottlingRate` with rate 6). Count frames from a trace,
not with requestAnimationFrame, which only counts the main thread's frames. The goal: the
overlay adds close to 0 ms a second to the page's main thread, and every animation keeps
its frame rate at 6x.
