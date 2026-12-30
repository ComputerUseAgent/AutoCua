// =====================================================================
// Shell terminal — while a shell command (or an AppleScript) runs, its lines take
// the tracking progress's place in the agent container; when it is done the
// tracking progress is back. The screen keeps the screenshot. Self-contained here. Driven by the
// backend's existing pywebview hooks:
//     window.shellStart() / window.shellResult() / window.shellEnd()  — shell terminal
//     window.webSearchStart() / window.webSearchEnd()                 — no-ops, see below
// A Three.js earth used to swap in here for web searches; it was removed — a web
// search now just leaves the live screenshot up. The two hooks stay defined (and
// do nothing) because service.py / script.js / chat_input.js still call them.
// DOM lives in container/agent/agent.tsx (#shellPanel/#shellTerminalContainer);
// globe_shell.css lays it over the tracking progress. Elements are resolved lazily (on
// each event), so this file's load order doesn't matter.
// =====================================================================
(function () {
    'use strict';

    /* ============================================================
       WEB SEARCH  (no visual — the screenshot stays up)
       ============================================================ */
    // The globe overlay was removed; these remain so the backend's
    // evaluate_js("window.webSearchStart()") and the run-end / stop paths in
    // script.js + chat_input.js keep resolving instead of throwing.
    window.webSearchStart = () => {};
    window.webSearchEnd = () => {};

    /* ============================================================
       SHELL TERMINAL  (coder-card style — transparent `>` cmd + dot loader,
       then an L-connector down to the output that comes back)
       ============================================================ */
    // Resolved lazily — re-query on each event.
    let shellTerminalContainer = null;
    let shellCmdText = null;
    let shellCmdLine = null;
    let shellProgress = null;
    let shellOutLine = null;
    let shellOutText = null;

    const resolveShellEls = () => {
        shellTerminalContainer = document.getElementById('shellTerminalContainer');
        shellCmdText = document.getElementById('shellCmdText');
        shellCmdLine = document.getElementById('shellCmdLine');
        shellProgress = document.getElementById('shellProgress');
        shellOutLine = document.getElementById('shellOutLine');
        shellOutText = document.getElementById('shellOutText');
    };

    let shellCmdStream = null;     // active command stream handle ({ stop })
    let shellOutStream = null;     // active output stream handle
    let shellCmdFull = '';         // full command text (to force-complete on result)
    let shellClear = null;         // the faded terminal's lines are cleared a moment later (shellEnd)

    // Smooth char-by-char streamer — a port of coder_card.js makeLineStreamer's
    // per-letter fade: each character is appended as a span that fades opacity
    // 0→1, a new one every SH_STAGGER ms, so the leading edge is a soft fade-in
    // wave (NOT a chunky substring jump). On done the spans are flattened back to
    // plain text so the caller can apply the shimmer cleanly. Returns { stop }.
    // FAST, coder-paced: reveal SH_STEP chars per SH_STAGGER tick (browser timers
    // clamp to a few ms, so batching is how you get real speed), each char fading
    // in over SH_CHAR_FADE — same per-letter fade mechanic as coder_card.js, same
    // brisk cadence (STEP 5 / 4ms / 30ms), not the earlier sluggish 1-char/22ms.
    const SH_STEP = 5;          // chars revealed per tick
    const SH_STAGGER = 4;       // ms between ticks
    const SH_CHAR_FADE = 30;    // ms opacity 0→1 per letter
    const streamChars = (element, text, onDone) => {
        element.textContent = '';
        const chars = Array.from(String(text));   // codepoint-safe (emoji/surrogates)
        let i = 0;
        let timer = null;
        const tick = () => {
            for (let n = 0; n < SH_STEP; n++) {
                if (i >= chars.length) {
                    element.textContent = element.textContent;   // flatten spans → plain text
                    timer = null;
                    if (onDone) onDone();
                    return;
                }
                const span = document.createElement('span');
                span.className = 'sh-char';
                span.textContent = chars[i];
                span.style.opacity = '0';
                span.style.transition = 'opacity ' + SH_CHAR_FADE + 'ms ease-out';
                element.appendChild(span);
                // First char shows instantly (no empty flash); the rest fade in.
                if (i === 0) span.style.opacity = '1';
                else requestAnimationFrame(() => { span.style.opacity = '1'; });
                i++;
            }
            timer = setTimeout(tick, SH_STAGGER);
        };
        tick();
        return { stop: () => { if (timer) { clearTimeout(timer); timer = null; } } };
    };

    const resetShellTerminal = () => {
        resolveShellEls();
        if (shellCmdStream) { shellCmdStream.stop(); shellCmdStream = null; }
        if (shellOutStream) { shellOutStream.stop(); shellOutStream = null; }
        shellCmdFull = '';
        if (shellCmdText) { shellCmdText.textContent = ''; shellCmdText.classList.remove('sh-shimmer'); }
        if (shellOutText) { shellOutText.textContent = ''; shellOutText.classList.remove('sh-shimmer'); }
        if (shellOutLine) { shellOutLine.classList.remove('show', 'fail'); }
        if (shellCmdLine) { shellCmdLine.classList.remove('running'); }
        if (shellProgress) { shellProgress.classList.remove('show'); }
    };

    // A command and output taller than the panel: their end shows and the top
    // fades (.sh-over, globe_shell.css), like a terminal that has scrolled.
    let overRO = null;
    const watchOverflow = () => {
        const term = document.getElementById('shellTerminalContainer');
        const body = term && term.querySelector('.sh-body');
        const lines = body && body.querySelector('.sh-lines');
        if (overRO || !lines || !('ResizeObserver' in window)) return;
        overRO = new ResizeObserver(() => {
            term.classList.toggle('sh-over', lines.offsetHeight > body.clientHeight + 1);
        });
        overRO.observe(lines);
        overRO.observe(body);
    };

    // Fade the terminal in over the tracking progress, and out again (#shellPanel).
    const setShellPanel = (on) => {
        const p = document.getElementById('shellPanel');
        if (p) p.classList.toggle('is-active', on);
    };

    window.shellStart = (command, label) => {
        clearTimeout(shellClear);  // not these lines: the agent works on while the last ones fade
        resetShellTerminal();
        if (!shellTerminalContainer) return;
        watchOverflow();

        setShellPanel(true);

        // Small coder spinner sits at the HEAD (right after `>`) the whole time the
        // command runs — never floats out to the wrapped line's end. Type the
        // command char-by-char; once typed, let it SHIMMER while we await the result.
        shellCmdFull = command || 'executing…';
        if (shellCmdLine) shellCmdLine.classList.add('running');  // blinking cursor dot after `>`
        if (shellProgress) shellProgress.classList.add('show');   // coder-style loading bar while running
        if (shellCmdText) {
            shellCmdStream = streamChars(shellCmdText, shellCmdFull, () => {
                shellCmdText.classList.add('sh-shimmer');
            });
        }
    };

    window.shellResult = (status, output) => {
        resolveShellEls();
        if (!shellTerminalContainer) return;

        // Command finished running — force-complete its stream (show the full
        // command even if the result beat the typewriter), drop the shimmer + loader.
        if (shellCmdStream) { shellCmdStream.stop(); shellCmdStream = null; }
        if (shellCmdText) { shellCmdText.textContent = shellCmdFull; shellCmdText.classList.remove('sh-shimmer'); }
        if (shellCmdLine) shellCmdLine.classList.remove('running');
        if (shellProgress) shellProgress.classList.remove('show');   // loading done

        const text = output
            ? (output.length > 120 ? output.substring(0, 120) + '…' : output)
            : (status === 'success' ? 'done' : 'failed');

        // Reveal the L-connected output line and type the result in — char-by-char
        // too, but WITHOUT shimmer (the shimmer is the command's running indicator).
        if (shellOutLine) {
            shellOutLine.classList.toggle('fail', status !== 'success');
            shellOutLine.classList.add('show');
        }
        if (shellOutText) {
            shellOutStream = streamChars(shellOutText, text);
        }
    };

    window.shellEnd = () => {
        resolveShellEls();
        setShellPanel(false);
        shellClear = setTimeout(resetShellTerminal, 700);
    };
})();
