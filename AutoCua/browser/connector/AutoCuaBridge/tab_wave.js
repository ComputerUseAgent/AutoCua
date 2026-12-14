// The wave over a page given to the agent (the side panel's Include tab, tools.js
// toolsInclude and toolsIncludeWave), so the person sees the tab go in (owner,
// 2026-12-14: "that animation happen in the tab"): the app's chat box wave
// (ui/chat_input/chat_input.tsx PairWave: the distortion-waves library, wave_lib.js,
// vertical, colorful) comes up over the page from its bottom right, by the panel's chat
// box. Run in the extension's own world of the page, after wave_lib.js. What it bends is
// the page's picture (`pic`, captureVisibleTab) in a layer of its own over the page,
// which takes no clicks and goes when the wave ends.
self.AutoCuaTabWave = async (pic) => {
  // a wave still going on the page gives way to the new one
  if (self.AutoCuaTabWaveEnd) self.AutoCuaTabWaveEnd();
  const img = new Image();
  img.src = pic;
  await img.decode();
  const host = document.createElement("div");
  host.style.cssText = "all: initial; position: fixed !important; inset: 0 !important; z-index: 2147483647 !important; pointer-events: none !important;";
  const layer = document.createElement("div");
  layer.style.cssText = "position: absolute; inset: 0;";
  host.attachShadow({ mode: "closed" }).append(layer);
  document.documentElement.append(host);
  const wave = new AutoCuaWave.WaveController(layer, layer);
  let timer = 0;
  const end = () => {
    if (self.AutoCuaTabWaveEnd !== end) return;
    self.AutoCuaTabWaveEnd = null;
    clearTimeout(timer);
    wave.destroy();
    host.remove();
  };
  self.AutoCuaTabWaveEnd = end;
  wave.update({
    type: "vertical",
    palette: "colorful",
    live: false,
    prewarm: false,
    resolution: Math.min(2, window.devicePixelRatio || 1),
    // The page's picture, cut to the layer: Chrome's has as many pixels to a CSS pixel
    // as the screen and the page's zoom give, and a scrollbar the layer does not cover.
    capture: ({ width, height, scale }) => {
      const c = document.createElement("canvas");
      c.width = Math.round(width * scale);
      c.height = Math.round(height * scale);
      const k = img.naturalWidth / window.innerWidth;
      c.getContext("2d").drawImage(img, 0, 0, width * k, height * k, 0, 0, c.width, c.height);
      return c;
    },
    onFinish: end,
  });
  await wave.prepare();
  const w = layer.clientWidth;
  const h = layer.clientHeight;
  const sw = Math.min(360, w * 0.45);
  wave.play({ source: { x: w - sw, y: h - 1, w: sw, h: 1 }, focus: null });
  // whatever happens to the wave, the layer goes
  timer = setTimeout(end, 8000);
};
