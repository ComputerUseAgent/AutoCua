// =====================================================================
// Tool line: what the agent does right now, one line at the bottom of the
// run's tool box (the agent container) and of each sub-agent box, under the
// screen, in one row (owner, 2026-12-20): the run's time ("0:42", from its
// start), the step's logo, then its words. A turn's opening beats say what
// they do ("snapshot taken", "mapping element", "connecting to agent
// service", "thinking"); a tool's words are its call, the JSON the agent sent
// (e.g. {"type": "left_click", "id": 14}). The agent's own message (Thinking,
// Next Goal, Memory) is not here: it is the strip's, at the bottom, where no
// tools are (script.js streamAgentText; owner, 2026-12-20).
//
// A new step's logo fades in over the last one as that fades out; new words
// slide in from below as the last slide up and out, whole (not typed), and a
// shine runs over them while they are on (as the browser extension's tool
// box shows them: sidepanel.js iconTo, sayLine). Words longer than the line
// show a line at a time: the logo stays, and each next line comes up in the
// last one's place. The strip's message comes the same way
// (window.toolWords).
//
// Only the logo on show is drawn, and a still one only once, so between
// steps the page draws nothing.
//
// A turn's steps, in order: the opening beats (snapshot, element tree,
// server, composing, then the loader till the packet lands, when it turns
// into the done tick; the last three all say "thinking"), then each tool the
// packet called, a beat apart (a longer one for a call that takes more
// lines); the next turn starts at its snapshot again.
//
// The backend drives it (ui/service.py), one event per turn:
//     window.toolFlow.onFlow('run_start')                    // the time starts
//     window.toolFlow.onFlow('turn', '{"hasImage":true}')    // the opening beats
//     window.toolFlow.onFlow('received', '{"tools":[{"name":"left_click","clicks":2,"call":{...}}]}')
//     window.toolFlow.onFlow('error', '{"text":"agent interrupted"}')     // the "!" step
//     window.toolFlow.onFlow('run_end')                      // all holds still
// A tool's `call` is the action the model sent (extract_tools in each
// agent's view.rs); without one (an agent built before it) the line shows the
// tool's name and the fields it came with. An image-less turn (a web search,
// a sub-agent turn) passes hasImage:false and skips the snapshot and the tree.
// window.toolFlow.reset() empties the line (a sent task, New chat);
// window.toolFlow.startTest() and stopTest() play a demo (opt-in, never on
// its own).
//
// A sub-agent box (container/sub_agents/sub_agents.js) gets a line of its
// own from window.createToolFlow(host, {kind}) -> {onFlow, reset, dispose},
// fed the same events. Four agents drive the lines:
// computer use, Coder, iOS/Android and the browser agent. Three send a tool
// called `click` and two send `scroll`, so a line knows which one drives it
// (toolSpec).
//
// tool_line.tsx is the run's host, tool_line.css the look, tool_logos.js
// the logos.
// =====================================================================
(function () {
    'use strict';

    var LOGOS = window.ToolLogos;
    var ICON = LOGOS.ICON, TICK_MS = LOGOS.TICK_MS;

    /* ---------------- "N tools used" (agent.tsx #toolUsedCount, not shown) ---------------- */
    function countEl() { return document.getElementById('toolUsedCount'); }
    window.setToolCount = function (n) {
        var el = countEl();
        if (el) el.textContent = String(Math.max(0, n | 0));
    };
    window.bumpToolCount = function () {
        var el = countEl();
        if (el) el.textContent = String((parseInt(el.textContent, 10) || 0) + 1);
    };
    window.resetToolCount = function () {
        var el = countEl();
        if (el) el.textContent = '0';
    };

    /* =====================================================================
       The steps. Each: shape (a logo in tool_logos.js), text (its words: an
       opening beat's own, a tool's call), tick (optional, it turns into the
       done tick once done) and phase (an opening beat: not counted in "N
       tools used", and it keeps the words on show when they are its own).
       ===================================================================== */

    // A turn's opening beats (a real run). The wait for the packet is told in
    // two beats: the composing sash holds for COMPOSE_MS, then the loader spins
    // until the packet lands and turns into the done tick. If the packet beats
    // the composing hold, the rest of the opening comes at catch-up pace
    // (startOpening, markReceived).
    var OPEN = {
        screenshot:  { shape: 'screen', text: 'snapshot taken', phase: true },
        mapping:     { shape: 'tree', text: 'mapping element', phase: true },
        communicate: { shape: 'server', text: 'connecting to agent service', phase: true },
        composing:   { shape: 'composing', text: 'thinking', phase: true },
        thinking:    { shape: 'loader', text: 'thinking', tick: true, phase: true },
    };

    // A tool's name -> its logo. left_click is split by click count; a few
    // more pick theirs from their call (toolSpec).
    var TOOL_MAP = {
        left_click_1: 'click1',
        left_click_2: 'click2',
        left_click_3: 'click3',
        right_click:  'clickR',
        input:        'pen',
        typewrite:    'pen',
        hotkey:       'keyboard',
        scroll:       'mouse',
        drag_drop:    'dragdrop',
        screenshot:   'camera',
        open_app:     'appbox',
        switch_app:   'appbox',
        wait:         'clock',
        web:          'globe',
        sub_agent:    'agent',
        minion:       'agent',
        agent_wait:   'clock',
        shell:        'shell',
        applescript:  'script',
        todo_list:    'todo',
        update_todo:  'todoUpd',
        rewrite_todo: 'todoUpd',
        scratchpad:   'book',
        done:         'loader',     // turns into the done tick, as the packet's loader does
        vault:        'vault',
        // mobile (iOS) action names: the iOS driver sends its flat action types.
        // click taps an element by [id], ground_click a raw point: the same finger.
        click:        'tap',
        ground_click: 'tap',
        // Android's system Back: a press of the phone's back button, the same finger.
        back:         'tap',
        // browser agent tool names: the browser driver's own set, from
        // AutoCua/browser/controller/view.rs. `input`, `scroll`, `wait`,
        // `scratchpad`, `todo_list`, `update_todo`, `rewrite_todo` and `done`
        // are already above and resolve correctly for a browser run; `click` and
        // `ground_click` collide with the phone's and are re-pointed in toolSpec below.
        keyboard:     'keyboard',
        hold_click:   'holdClick',
        ground_drag:  'dragdrop',
        run_script:   'shell',
        new_tab:      'newTab',
        switch_tab:   'switchTab',
        close_tab:    'closeTab',
        update_tab:   'updateTab',
        navigate_tab: 'navigateTab',
        dialog:       'mouseClick',
        skills:       'skill',
        index:        'idxNew',
        index_read:   'idxRead',
        more:         'imgEat',
        exit_scrape_mode: 'scrapeX',
    };

    // video_player carries its sub-command in `value` (iOS router: play/pause/close/streaming).
    var VIDEO_MAP = { play: 'phonePlay', pause: 'phonePause', close: 'phoneClose', streaming: 'phoneCheck' };

    // The demo (window.toolFlow.startTest): one turn and its calls, looped
    // till stopped.
    var DEMO_CALLS = [
        { name: 'left_click', call: { type: 'left_click', id: 14 } },
        { name: 'input', call: { type: 'input', id: 14, text: 'weather in Paris', enter: true } },
        { name: 'scroll', call: { type: 'scroll', direction: 'down', amount: 3 } },
        { name: 'hotkey', call: { type: 'hotkey', keys: ['cmd', 'l'] } },
        { name: 'web', call: { type: 'web', query: 'weather in Paris tomorrow' } },
        { name: 'shell', call: { type: 'shell', command: 'ls -la ~/Downloads | head -20 && echo "a command long enough to take more than one line, so the line shows it a line at a time"' } },
        { name: 'todo_list', call: { type: 'todo_list', items: ['open the site', 'search', 'read the forecast'] } },
        { name: 'scratchpad', call: { type: 'scratchpad', text: 'tomorrow: 18 degrees and sun' } },
        { name: 'done', call: { type: 'done', text: 'Tomorrow in Paris: 18 degrees and sun.' } },
    ];

    /* ---------------- timing ---------------- */
    var SLIDE_MS = 450;        // words sliding in or out (== tool_line.css .tl-in, .tl-out)
    var FADE_MS = 240;         // a logo fading in or out (== tool_line.css .tl-logo)
    var PAGE_MS = 1100;        // a line of long words, before the next one comes up (the strip's too)
    var STEP_GAP_MS = 950;     // between the opening beats
    var COMPOSE_MS = 5000;     // the composing sash's own beat before the loader takes over
    var CATCHUP_MS = 500;      // the opening's pace once the packet has already landed
    var DONE_HOLD_MS = 700;    // the done tick shows a beat before the turn's tools
    var TOOL_GAP_MS = 800;     // between a turn's tools, the least
    var TOOL_MAX_MS = 4000;    // and the most, for a call that takes many lines
    var TOOL_TICK_MS = 300;    // a tool that ends in the tick (done) turns into it after this
    var CALL_MAX = 4000;       // a call's characters shown; the rest are cut
    var DEMO_THINK_MS = 9000, DEMO_HOLD_MS = 2200, DEMO_FADE_MS = 450;

    /* ---------------- drawing: only the logo on show ---------------- */
    // One requestAnimationFrame loop for every line. It runs only while a logo
    // on show moves (or the tick fades in over one) and stops once every one
    // is still; a new step, a step done, or a line coming into sight wakes it.
    var lines = [];
    var rafId = 0;
    function wake() { if (!rafId) rafId = requestAnimationFrame(frame); }
    function frame(now) {
        rafId = 0;
        var more = false;
        for (var i = 0; i < lines.length; i++) if (lines[i].draw(now)) more = true;
        if (more) rafId = requestAnimationFrame(frame);
    }

    // Draws a step's logo for `now`; true while it moves (it wants the next
    // frame). A still one is drawn once: a vector shape or the "!" (their
    // painters are `still`), the tick once it has faded in, and any logo of a
    // line whose run is over (`frozen`).
    function drawLogo(step, now, frozen) {
        var ctx = step._ctx, c = ICON / 2;
        var ticking = step.tick && step.state === 'done';
        var k = ticking ? Math.min(1, (now - step._doneAt) / TICK_MS) : 0;
        var look = ticking ? (k < 1 ? 'morph' : 'tick') : 'logo';
        var still = look === 'tick' || (look === 'logo' && (step._painter.still || frozen));
        if (still && step._drawn === look) return false;
        ctx.clearRect(0, 0, ICON, ICON);
        if (look === 'logo') {
            step._painter(ctx, c, c, now, 1);
        } else if (look === 'morph') {
            step._painter(ctx, c, c, now, 1 - k);
            LOGOS.drawTick(ctx, c, c, k);
        } else {
            LOGOS.drawTick(ctx, c, c, 1);
        }
        ctx.globalAlpha = 1;
        step._drawn = still ? look : '';
        return !still;
    }

    /* ---------------- the line's row ---------------- */
    function el(tag, cls) {
        var e = document.createElement(tag);
        e.className = cls;
        return e;
    }
    // A logo: a canvas, the logo's size at the screen's pixel ratio.
    function logoCanvas() {
        var canvas = document.createElement('canvas');
        var dpr = window.devicePixelRatio || 1;
        canvas.width = ICON * dpr;
        canvas.height = ICON * dpr;
        canvas.getContext('2d').scale(dpr, dpr);
        return canvas;
    }
    // The row (tool_line.css .tl-row): the run's time, the logo's box, where a
    // new logo fades in over the last, and the words' box, where new words
    // come over the last.
    function makeParts(host) {
        var row = el('div', 'tl-row'), time = el('span', 'tl-time');
        var logo = el('span', 'tl-logo'), say = el('span', 'tl-say');
        row.appendChild(time);
        row.appendChild(logo);
        row.appendChild(say);
        host.appendChild(row);
        return { time: time, logo: logo, say: say };
    }
    // The run's time: m:ss, h:mm:ss past an hour.
    function clockText(s) {
        var h = Math.floor(s / 3600), m = Math.floor(s / 60) % 60, sec = s % 60;
        return (h ? h + ':' + (m < 10 ? '0' : '') : '') + m + ':' + (sec < 10 ? '0' : '') + sec;
    }
    // A new logo fades in over the last one as that fades out (.tl-out). One
    // fades out at a time: an older one still fading goes at once.
    function logoTo(logo, canvas) {
        var old = logo.lastElementChild;
        if (old) {
            dropLeaving(logo);
            old.classList.add('tl-out');
            setTimeout(function () { old.remove(); }, FADE_MS);
        }
        logo.appendChild(canvas);
    }
    function dropLeaving(box) {
        var gone = box.querySelectorAll('.tl-out');
        for (var i = 0; i < gone.length; i++) gone[i].remove();
    }

    /* ---------------- words: whole, a line at a time ---------------- */
    // Words in a box one line tall (a line's .tl-say, the strip's
    // #agentText): new ones slide in from below as the last slide up and out
    // (.tl-in, .tl-out), one leaving at a time. Words longer than the line
    // wrap (.tl-text) and show their first line; each next one comes up in
    // its place PAGE_MS later, and the last one stays. `shine`: a shine runs
    // over them while they are on. Returns how many lines they take (0 in a
    // box not shown).
    function sayTo(box, text, shine) {
        for (var n = box.firstChild, next; n; n = next) {    // words put in by hand (the strip's "Stopping agent...")
            next = n.nextSibling;
            if (n.nodeType !== 1) box.removeChild(n);
        }
        var old = box.lastElementChild;
        if (old) {
            dropLeaving(box);
            hold(old);
            var band = old.querySelector('.tl-shine');
            if (band) band.remove();
            old.classList.remove('tl-in');
            old.classList.add('tl-out');
            setTimeout(function () { old.remove(); }, SLIDE_MS);
        }
        var w = el('span', 'tl-word tl-in');
        var t = el('span', 'tl-text');
        t.textContent = text;
        w.appendChild(t);
        if (shine) w.appendChild(el('i', 'tl-shine'));
        box.appendChild(w);
        return text ? page(w, t) : 1;
    }
    // A word's paging: its text moves up a line (tool_line.css .tl-text) each
    // PAGE_MS till its last line is on. Measured again when its size changes
    // (fit, by the ResizeObserver): a box that shows only later (the line
    // under a question) starts then, and wider or narrower words keep a line
    // of theirs on.
    var sizes = typeof ResizeObserver === 'function'
        ? new ResizeObserver(function (entries) {
            for (var i = 0; i < entries.length; i++) if (entries[i].target._fit) entries[i].target._fit();
        })
        : null;
    function page(w, t) {
        var k = 0, lh = 0, n = 0;
        function measure() {
            lh = parseFloat(getComputedStyle(t).lineHeight) || 0;
            n = lh ? Math.round(t.offsetHeight / lh) : 0;
        }
        function place() { t.style.transform = k ? 'translateY(' + (-k * lh) + 'px)' : ''; }
        function up() {
            w._pager = 0;
            measure();
            if (k + 1 < n) {
                k++;
                place();
            }
            if (k + 1 < n) w._pager = setTimeout(up, PAGE_MS);
        }
        t._fit = function () {
            if (!t.isConnected) { hold(w); return; }
            measure();
            if (!n) return;                                       // not shown: again once it is
            if (k > n - 1) { k = n - 1; place(); }
            if (k + 1 < n && !w._pager) w._pager = setTimeout(up, PAGE_MS);
        };
        w._text = t;
        measure();
        if (k + 1 < n) w._pager = setTimeout(up, PAGE_MS);
        if (sizes) sizes.observe(t);
        return n;
    }
    // A word holds still: no more lines come up.
    function hold(w) {
        clearTimeout(w._pager);
        w._pager = 0;
        if (w._text) {
            if (sizes) sizes.unobserve(w._text);
            w._text._fit = null;
            w._text = null;
        }
    }

    function clearArr(a) { for (var i = 0; i < a.length; i++) clearTimeout(a[i]); a.length = 0; }

    // A tool's words: its call (`call`, the action the model sent), written as
    // Python writes JSON (a space after each comma and colon), cut at CALL_MAX
    // characters. Without one: its name and the fields it came with.
    var ELLIPSIS = String.fromCharCode(0x2026);
    function callText(p) {
        var call = p.call;
        if (!call || typeof call !== 'object') {
            call = { type: p.name };
            Object.keys(p).forEach(function (k) { if (k !== 'name' && k !== 'call') call[k] = p[k]; });
        }
        var s = jsonText(call);
        return s.length > CALL_MAX ? s.slice(0, CALL_MAX) + ELLIPSIS : s;
    }
    function jsonText(v) {
        if (Array.isArray(v)) return '[' + v.map(jsonText).join(', ') + ']';
        if (v && typeof v === 'object') {
            return '{' + Object.keys(v).map(function (k) { return JSON.stringify(k) + ': ' + jsonText(v[k]); }).join(', ') + '}';
        }
        var s = JSON.stringify(v);
        return s === undefined ? 'null' : s;
    }

    /* =====================================================================
       createFlow(opts): one line with its own steps, timers and run state,
       so several can run at once. opts.main is the run's own line
       (window.toolFlow): it reads the agent-mode picker, counts its tools
       ("N tools used") and has the demo.
       Any other is a sub-agent box's line (window.createToolFlow): opts.kind
       ('browser' or 'mobile') fixes its logos, and it does none of those.
       attach(host) gives it its box; until then onFlow does nothing.
       ===================================================================== */
    function createFlow(opts) {
        var main = !!opts.main;
        var host = null;                 // the line's box (.tool-line)
        var parts = null;                // its row, made when its run starts (makeParts)
        var cur = null;                  // the step on show
        var shown = null;                // the words on show
        var seen = true;                 // the line is in sight (IntersectionObserver)
        var frozen = false;              // its run is over: the shine is off, the logo holds still
        var io = null;
        var clockAt = 0, clockTimer = 0;

        /* ---------------- the line ---------------- */
        // A step comes on: its logo over the last one, its words over the last.
        // An opening beat with the words on show keeps them: only its logo
        // changes ("thinking" from the composing sash to the loader).
        function show(step) {
            if (!parts) parts = makeParts(host);
            var canvas = logoCanvas();
            step._ctx = canvas.getContext('2d');
            step._painter = (LOGOS.SHAPES[step.shape] || LOGOS.SHAPES.loader)();
            step._drawn = '';
            logoTo(parts.logo, canvas);
            if (!(step.phase && step.text === shown)) step.lines = say(step.text);
            cur = step;
            wake();
        }
        function say(text) {
            shown = text;
            return sayTo(parts.say, text, !frozen);
        }
        function draw(now) {
            if (!host || !seen || !cur) return false;
            return drawLogo(cur, now, frozen);
        }
        // The run's time: from its start, shown each whole second.
        function startClock() {
            clearTimeout(clockTimer);
            clockAt = Date.now();
            tickClock();
        }
        function tickClock() {
            var ms = Date.now() - clockAt;
            if (parts) parts.time.textContent = clockText(Math.floor(ms / 1000));
            clockTimer = setTimeout(tickClock, 1000 - (ms % 1000));
        }
        function stopClock() { clearTimeout(clockTimer); clockTimer = 0; }
        // The run is over: the time stops, the shine stops, the words hold
        // and the last logo holds still (one more draw for a moving one; a tick
        // still fading in finishes first).
        function settle() {
            frozen = true;
            stopClock();
            if (host) {
                host.querySelectorAll('.tl-shine').forEach(function (band) { band.remove(); });
                host.querySelectorAll('.tl-word').forEach(hold);
            }
            wake();
        }

        /* ---------------- the steps on it ---------------- */
        // The one way a step comes on. `done`: its end is already known, so it
        // comes on done (a tick step's tick fades in over its logo).
        function addStep(spec, done) {
            var step = { shape: spec.shape, tick: spec.tick, phase: spec.phase, text: spec.text, state: 'active', lines: 1 };
            if (done) {
                step.state = 'done';
                step._doneAt = performance.now();
            }
            show(step);
            return step;
        }
        // A step done: a tick step turns into the done tick (it fades in over the logo).
        function complete(step) {
            if (!step || step !== cur || step.state === 'done') return;
            step.state = 'done';
            step._doneAt = performance.now();
            wake();
        }

        /* ---------------- driver state ---------------- */
        // The demo is opt-in only (window.toolFlow.startTest()); it never runs on its own.
        var demoOn = false, demoTimer = null;
        // True only between run_start and run_end. onFlow drops everything else while
        // it's false, so a stopped run's trailing events can't leak into a new chat.
        var runActive = false;
        var thinkingStep = null, receivedEarly = false, openingDone = true;
        // openNext advances the opening; markReceived calls it early (and flips
        // fastOpening) when the packet lands before the composing beat is up.
        var openNext = null, fastOpening = false;
        var openTimers = [], tickTimers = [], toolQ = [], toolTimer = null;
        // Which agent drives it, read once at run_start: the main line asks the
        // agent-mode picker's DOM mirror (what chat_input.js sends the backend), a
        // sub-agent box's line knows its kind.
        var mobileRun = false, browserRun = false;
        function pickerMode() {
            var mw = document.getElementById('agentModeWrap');
            return mw ? mw.dataset.mode : '';
        }

        function clearChain() {
            runActive = false;                 // the run this line belonged to is over for us
            frozen = false;
            clearArr(openTimers); clearArr(tickTimers);
            clearTimeout(toolTimer); toolTimer = null; toolQ.length = 0;
            clearTimeout(demoTimer);
            stopClock();
            thinkingStep = null; receivedEarly = false; openingDone = true;
            openNext = null; fastOpening = false;
            cur = null;
            parts = null;
            shown = null;
            if (host) {
                host.querySelectorAll('.tl-word').forEach(hold);
                host.textContent = '';
                host.style.opacity = '';
            }
            if (main) window.resetToolCount();
        }
        // A run starts on the line: its time, then its steps.
        function begin() {
            parts = makeParts(host);
            startClock();
        }

        /* ---------------- the demo (loops till stopped) ---------------- */
        function runDemo() {
            if (!demoOn || !host) return;
            clearChain();
            begin();
            startOpening(true);
            demoTimer = setTimeout(function () { markReceived(DEMO_CALLS); }, DEMO_THINK_MS);
        }
        // All its calls shown: it fades and starts again.
        function demoAgain() {
            if (host) host.style.opacity = '0';
            demoTimer = setTimeout(runDemo, DEMO_FADE_MS);
        }
        function stopDemo() {
            if (!demoOn) return;
            demoOn = false;
            clearChain();
        }

        /* ---------------- a turn ----------------
           The opening beats come ~1 s apart; the loader holds till the real
           `received` event turns it into the done tick; the turn's tools
           queue behind the opening, then come a beat apart. */
        function startOpening(hasImage) {
            clearArr(openTimers);
            openingDone = false; thinkingStep = null; receivedEarly = false; fastOpening = false;
            var specs = [];
            if (hasImage) { specs.push(OPEN.screenshot); specs.push(OPEN.mapping); }
            specs.push(OPEN.communicate);
            specs.push(OPEN.composing);
            specs.push(OPEN.thinking);
            var i = 0;
            function play() {
                var sp = specs[i];
                if (sp === OPEN.thinking) {
                    openingDone = true;
                    openNext = null;                             // the opening is done: nothing left to hurry
                    if (receivedEarly) {                         // the packet is already here: it comes on done
                        receivedEarly = false;
                        addStep(sp, true);
                        playTools(DONE_HOLD_MS);
                    } else {
                        thinkingStep = addStep(sp);              // stays on (the loader spins) till received
                    }
                } else {
                    addStep(sp);
                }
                i++;
                if (i < specs.length) {
                    // the composing sash gets its own, longer beat, unless the packet
                    // already landed: then the rest comes at catch-up pace
                    var wait = fastOpening ? CATCHUP_MS
                        : (sp === OPEN.composing ? COMPOSE_MS : STEP_GAP_MS);
                    openTimers.push(setTimeout(play, wait));
                }
            }
            openNext = play;
            play();
        }
        // received{tools}: the packet arrived: the loader turns into the done
        // tick, then this turn's tools come.
        function markReceived(tools) {
            toolQ = (tools || []).slice();
            if (thinkingStep) {
                complete(thinkingStep);
                thinkingStep = null;
                playTools(DONE_HOLD_MS);
                return;
            }
            receivedEarly = true;                                // handled when the loader comes on
            // The LLM beat the opening (often well under COMPOSE_MS): the rest of it
            // comes at catch-up pace, so the line keeps up with the real run.
            if (openNext) {
                fastOpening = true;
                clearArr(openTimers);
                openTimers.push(setTimeout(openNext, CATCHUP_MS));
            }
        }
        // The turn's tools, one after another (`wait` before the first): each
        // stays TOOL_GAP_MS, or a line's PAGE_MS for each line of its call, up
        // to TOOL_MAX_MS.
        function playTools(wait) {
            if (toolTimer || !openingDone || !toolQ.length) return;
            if (wait) {
                toolTimer = setTimeout(function () { toolTimer = null; playTools(); }, wait);
                return;
            }
            var sp = toolSpec(toolQ.shift());
            var st = addStep(sp);
            if (main) window.bumpToolCount();                     // every schema tool counts (incl. done)
            if (sp.tick) tickTimers.push(setTimeout(function () { complete(st); }, TOOL_TICK_MS));
            var beat = Math.min(TOOL_MAX_MS, Math.max(TOOL_GAP_MS, st.lines * PAGE_MS));
            if (toolQ.length) toolTimer = setTimeout(function () { toolTimer = null; playTools(); }, beat);
            else if (demoOn) demoTimer = setTimeout(demoAgain, beat + DEMO_HOLD_MS);
        }
        function toolSpec(p) {
            p = p || {};
            var name = p.name || '';
            if (name === 'left_click') { var c = p.clicks || 1; name = c >= 3 ? 'left_click_3' : (c === 2 ? 'left_click_2' : 'left_click_1'); }
            var shape = TOOL_MAP[name] || 'loader';
            // Mobile (iOS) variants: 'scroll' is shared with desktop, so only a mobile
            // run swaps the mouse for the swiping phone; video_player picks its sign
            // from the sub-command.
            if (mobileRun && name === 'scroll') shape = 'phoneScroll';
            if (name === 'video_player') shape = VIDEO_MAP[p.value] || VIDEO_MAP.streaming;
            // The browser's click. TOOL_MAP.click is the iOS finger, because the iOS
            // driver sends that flat name, and the browser driver sends it too
            // meaning a mouse click on a page. Without this a browser click would
            // draw a phone.
            if (browserRun && (name === 'click' || name === 'ground_click')) shape = 'mouseClick';
            // run_script with type "scrape" is the way into scraping mode (its own
            // tools follow, `more` to `exit_scrape_mode`); any other script keeps the shell.
            if (name === 'run_script' && p.script_type === 'scrape') shape = 'scrape';
            return { shape: shape, tick: name === 'done', text: callText(p) };
        }
        // The "!" step: the agent interrupted (Stop) or a backend/LLM error. Not a
        // tool, so it isn't counted; it caps the line with a short explanation.
        function showError(text) {
            clearArr(openTimers); clearTimeout(toolTimer); toolTimer = null; toolQ.length = 0;
            thinkingStep = null; receivedEarly = false; openingDone = true; openNext = null;
            addStep({ shape: 'error', text: text || 'something went wrong' });
        }

        /* ---------------- backend bridge ---------------- */
        // The backend (ui/service.py) calls window.toolFlow.onFlow('<event>', '<json payload>');
        // a sub-agent box's line gets the same events from sub_agents.js.
        function onFlow(event, payload) {
            if (!host) return;
            // Events are RUN-SCOPED: anything that arrives once the line was emptied
            // (New chat / send, both via reset()) or after run_end belongs to a
            // finished run and is dropped. The driver sends its "!" only AFTER its
            // loop exits and cleanup runs, so a stop and a jump straight to a new
            // chat would otherwise land that "!" in the fresh line.
            if (!runActive && event !== 'run_start') return;
            var p = {};
            if (payload) { try { p = JSON.parse(payload); } catch (e) { p = {}; } }
            switch (event) {
                case 'run_start':
                    if (main) { mobileRun = pickerMode() === 'mobile'; browserRun = pickerMode() === 'browser'; }
                    else { mobileRun = opts.kind === 'mobile'; browserRun = opts.kind === 'browser'; }
                    stopDemo(); clearChain();
                    begin();
                    runActive = true;                             // after clearChain, which clears it
                    break;
                case 'turn':      startOpening(!!p.hasImage); break;
                case 'received':  markReceived(p.tools); break;   // the tick, then this turn's tools
                case 'error':     showError(p.text); break;       // the "!" step (stop / backend error)
                case 'run_end':   settle(); runActive = false; break;   // the last step stays, still
            }
        }

        /* ---------------- its box and its life ---------------- */
        // host: the line's box (.tool-line), or a box holding one. Once attached the
        // shared loop draws its logos; it skips them while the line is out of sight.
        function attach(root) {
            host = root.classList.contains('tool-line') ? root : root.querySelector('.tool-line');
            if (!host) return;
            if (lines.indexOf(flow) < 0) lines.push(flow);
            if (typeof IntersectionObserver === 'function') {
                io = new IntersectionObserver(function (entries) {
                    seen = entries[entries.length - 1].isIntersecting;
                    if (seen) wake();
                });
                io.observe(host);
            }
        }
        // A sub-agent box is gone: its timers stop, its steps go, it leaves the
        // loop, and its box is dropped, so a late event finds no line.
        function dispose() {
            clearChain();
            var i = lines.indexOf(flow);
            if (i >= 0) lines.splice(i, 1);
            if (io) io.disconnect();
            io = null; host = null;
        }

        var flow = {
            draw: draw, onFlow: onFlow, reset: clearChain, attach: attach, dispose: dispose,
            stopDemo: stopDemo, startDemo: function () { if (!demoOn) { demoOn = true; runDemo(); } },
        };
        return flow;
    }

    // The run's own line: the tool box's (tool_line.tsx, #toolLine), attached below.
    var mainFlow = createFlow({ main: true });
    window.toolFlow = {
        onFlow: mainFlow.onFlow,
        reset: mainFlow.reset,
        stopTest: mainFlow.stopDemo,
        startTest: mainFlow.startDemo,
    };
    // A sub-agent box's own line (container/sub_agents/sub_agents.js): host is its
    // .tool-line; kind ('browser' or 'mobile') fixes its click and scroll logos.
    // It is driven like the run's (onFlow, run-scoped) but counts no tools and has
    // no demo; dispose() ends it for good.
    window.createToolFlow = function (host, o) {
        var f = createFlow({ kind: o && o.kind });
        if (host) f.attach(host);
        return { onFlow: f.onFlow, reset: f.reset, dispose: f.dispose };
    };
    // The strip above the chat box shows the agent's message in these words
    // (script.js streamAgentText): whole, a line at a time, with no shine, each
    // move at the strip's speed (chat_input.css .agent-text). hold(box): no more
    // lines come up there.
    window.toolWords = {
        say: function (box, text) { return sayTo(box, text == null ? '' : String(text), false); },
        hold: function (box) { if (box) box.querySelectorAll('.tl-word').forEach(hold); },
    };

    // The run's line is in the page from the start (index.js renders it before
    // the classic scripts run); attach it once the page is parsed.
    function mount() {
        var host = document.getElementById('toolLine');
        if (host) mainFlow.attach(host);
    }
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', mount);
    else mount();
})();
