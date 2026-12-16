// CLI stage orchestrator.
//
// Owns the #cliContainer panel (slides up on cli_await; cli/cli_stage.css) and a registry
// of live coder cards keyed by task_id (the card component is cli/cli_container/coder_card.js).
// It just ROUTES the window.cli* event stream (the same events the Telegram banner consumes,
// pushed by app.py send_cli_event_to_frontend) to the right card. Split this way so adding
// more agents later is easy — give each its own card + container slot.
//
// For now: ONE card, centered in #cliContainer. (Multiple agents → multiple stacked
// containers is the next step; the registry below already supports N cards.)
//
// Coder: ONE card for the whole chat: a chat with a terminal box under it. The box
// greets ("Hi! How can I help you!"; picked in a fresh chat, once the CoderUse bot has
// come in and stands on the chat box: chat_input/mode_bot.js), your messages show as the
// normal chat's bubbles, the box carries the agent's words while a run goes (and the
// run's tool chain, its tracking progress and its minions' bots: coder_card.js), the
// run's CoderUse bot stands beside it (in a fresh chat it comes in from its left), and
// the answer lands in the chat's reply box, that bot beside it; it all stays: at a run's
// end the card goes back to waiting instead of being replaced. A reopened coder chat
// fills it with its messages and answers. The chat box's Auto / Manual pill
// (agent_mode.js) hands the box's prompt to you (Manual) or to the agent.
//
// NOTE: script.js assigns its window.cli* inside a DOMContentLoaded handler, so we install
// ours on the macrotask AFTER DOMContentLoaded to win the override.
(function () {
    'use strict';

    var MAX_VISIBLE = 3;               // at most 3 coder cards stacked ("piped") at once
    var cards = new Map();             // task_id -> card (VISIBLE cards only)
    var queue = [];                    // FIFO of { taskId, desc } waiting for a free slot
    var subagentParent = new Map();      // subagent id -> parent task_id
    var idleCard = null;               // the waiting terminal shown in Coder
    var clearTimer = null;             // the deferred end-of-run wipe — cancellable, so a
                                       // run starting inside its 600ms window isn't destroyed
    var boxes = new Map();             // Computer use: task_id -> its coder box's card (mountBox)
    var boxSubagents = new Map();        // ...and subagent id -> its box's task_id

    function getContainer() { return document.getElementById('cliContainer'); }
    // 1 card -> full-size; 2 -> halves; 3 -> thirds (drives the height transition in CSS).
    function syncLayout() {
        var c = getContainer(); if (!c) return;
        c.classList.toggle('n2', cards.size === 2);
        c.classList.toggle('n3', cards.size === 3);
    }

    function injectPanel() {
        var grid = document.getElementById('mainGrid');
        if (!grid) return false;
        if (!document.getElementById('cliContainer')) {
            var panel = document.createElement('div');
            panel.id = 'cliContainer';
            panel.setAttribute('aria-hidden', 'true');
            grid.appendChild(panel);
        }
        return true;
    }

    function clearAll() {
        clearTimer = null;
        // A NEW run started before this deferred wipe fired (await_end schedules it
        // +600ms out, and the backend's await poll can lag the visible task end by a
        // second) — never clear out from under a live run: it would destroy its card.
        // The new run's own await_end reschedules.
        if (awaitActive) return;
        var c = getContainer();
        // Coder: the terminal is the chat's, never wiped. A run that died without
        // its cliTaskEnd (backend error / stop teardown) just goes back to waiting.
        if (coderPinned) {
            Array.from(cards.keys()).forEach(function (id) { demote(id, 'stopped', ''); });
            queue.length = 0;
            subagentParent.clear();
            if (!idleCard) mountIdle();
            return;
        }
        cards.forEach(function (card) { if (card && card.dispose) card.dispose(); });
        if (c) { c.innerHTML = ''; c.classList.remove('n2', 'n3'); }
        cards.clear();
        queue.length = 0;
        subagentParent.clear();
        idleCard = null;                  // innerHTML wiped it too
        runChat = null;
    }

    // Coder gets the chat card (coder_card.js, its header): its terminal box holds the
    // run's tool chain and tracking progress. The other modes keep the plain
    // `> AutoCua Code` card.
    function cardOpts() {
        if (!coderPinned) return {};
        return { header: 'AutoCua Code' };
    }

    // One agent row: left tool-chain | center terminal | right scratchpad. In Coder
    // the terminal alone (its chain and tracking are in its box). Shared by the
    // live cards and the idle placeholder so they're the same shape.
    function buildUnit(card) {
        var sides = !coderPinned;
        var unit = document.createElement('div');
        unit.className = 'cc-agent';
        if (sides && card.chainEl) unit.appendChild(card.chainEl);     // "Tool response" — LEFT
        var wrap = document.createElement('div');
        wrap.className = 'cc-card-wrap';
        wrap.appendChild(card.el);                                     // terminal — CENTER
        unit.appendChild(wrap);
        if (sides && card.trackEl) unit.appendChild(card.trackEl);     // "tracking progress" — RIGHT
        return unit;
    }

    // Mount one coder agent appended BELOW any existing card, then fade/slide it
    // in. Oldest stays on top.
    function mountAgent(taskId, desc) {
        var c = getContainer();
        if (!c || !window.CliCoderCard || cards.has(taskId)) return;
        clearTimeout(clearTimer); clearTimer = null;   // the last run's deferred wipe is moot
        if (runChat == null) runChat = window.currentSessionId || null;

        // Coder: PROMOTE the waiting terminal rather than swapping it out. It is already
        // the same card, in the same place, with the chat's lines in it — tearing it down
        // and sliding an identical replacement up from 16px is exactly the jitter you see
        // on send. Promotion just starts the run, so the terminal simply carries on (its box
        // opens into the run's tool box). Nothing to animate, nothing to repaint.
        if (idleCard && !cards.size) {
            var promoted = idleCard;
            var pUnit = promoted._unit;
            idleCard = null;                                   // it's a live card now
            pUnit.classList.remove('cc-idle');
            cards.set(taskId, promoted);
            syncLayout();
            if (promoted.begin) promoted.begin();              // opening phase starts NOW
            if (!runEnded && promoted.botIn) promoted.botIn();  // its bot beside the box
            return;
        }

        unmountIdle();                    // (other modes / extra agents) idle makes way
        // Coder beside another live card (no idle one to promote): a fresh Coder card,
        // the agent's from the start (begin below), like a promoted one
        var opts = cardOpts();
        if (coderPinned) opts.idle = true;
        var card = window.CliCoderCard.create(desc, opts);
        var unit = buildUnit(card);
        unit.classList.add('entering');
        card._unit = unit;
        c.appendChild(unit);
        cards.set(taskId, card);
        syncLayout();
        if (coderPinned && card.begin) {
            card.begin();
            if (isCoderCard(card) && !runEnded && card.botIn) card.botIn();
        }
        // strip .entering next frame so it transitions in (and after the .two height change lands)
        if (window.requestAnimationFrame) requestAnimationFrame(function () { unit.classList.remove('entering'); });
        else unit.classList.remove('entering');
    }

    // Remove a visible agent instantly (its task ended), then pull the next queued one (if any).
    function unmountAgent(taskId) {
        var card = cards.get(taskId);
        if (!card) return;
        if (card.dispose) card.dispose();
        if (card._unit && card._unit.parentNode) card._unit.parentNode.removeChild(card._unit);
        cards.delete(taskId);
        syncLayout();
        if (!cards.size) runChat = null;                    // no run left to belong to a chat
        if (queue.length) { var next = queue.shift(); mountAgent(next.taskId, next.desc); }
        else if (coderPinned && !cards.size) mountIdle();   // back to the waiting terminal
    }

    // Computer use: a coder the main agent starts gets its own box in the chat, under the
    // main agent's box (container/sub_agents/sub_agents.js), not the stage. Its card
    // (coder_card.js, {box: true}) is kept apart from `cards`: no cap, no queue, and
    // clearAll / demote never see it. The stack disposes the card once its box is gone
    // (closed at the coder's end, or all cleared: a send, New chat, another chat, the
    // run's reply), and from then on its events are not routed any more.
    function mountBox(taskId, desc, agentId) {
        if (boxes.has(taskId) || !window.CliCoderCard) return;
        var card = window.CliCoderCard.create(desc, { box: true });
        var dispose = card.dispose;
        card.dispose = function () {
            if (boxes.get(taskId) === card) dropBox(taskId);
            dispose();
        };
        boxes.set(taskId, card);
        window.subAgents.mountCoder(taskId, card, agentId);
        if (!card.el.isConnected) card.dispose();     // the stack had no place for it
    }
    function dropBox(taskId) {
        boxes.delete(taskId);
        boxSubagents.forEach(function (parent, m) { if (parent === taskId) boxSubagents.delete(m); });
    }

    // Coder: the run is over, its terminal goes back to waiting (the reverse of the
    // promotion in mountAgent) with everything it showed still in it. Late events for
    // the old task id find no card and are dropped.
    // A card that is not the Coder terminal (a Computer use run's coder, still
    // going when a coder chat was opened), or one whose chat was left for another
    // coder chat mid-run (pendingHistory), is not kept: a fresh terminal takes
    // its place, with that chat's rows.
    function isCoderCard(card) { return !!(card && card.el && card.el.classList.contains('has-head')); }
    function demote(taskId) {
        var card = cards.get(taskId);
        if (!card) return;
        cards.delete(taskId);
        syncLayout();
        // only this card's minions stop routing (another card's run may still be going)
        subagentParent.forEach(function (parent, m) { if (parent === taskId) subagentParent.delete(m); });
        if (card.finish) card.finish();
        if (isCoderCard(card) && !idleCard && !pendingHistory) {
            if (card._unit) card._unit.classList.add('cc-idle');
            idleCard = card;
        } else {
            if (card.dispose) card.dispose();
            if (card._unit && card._unit.parentNode) card._unit.parentNode.removeChild(card._unit);
        }
        // the Coder run is over (not merely another card beside it, e.g. a Computer use
        // coder's: that would cost the live Coder run its answer)
        if (isCoderCard(card)) {
            runEnded = true;
            runChat = null;
            if (card.botEnd) card.botEnd();     // no answer took it over (it was printed: nothing)
        }
        if (coderPinned && !idleCard) mountIdle();
    }

    // Coder PINS the stage open: the terminal is that mode's home screen, so
    // the panel slides up the moment the mode is picked and stays after a run
    // ends (empty, waiting for the next task) instead of sliding away. Every
    // other mode keeps the original behaviour — the stage exists only for the
    // duration of a cli_await.
    var coderPinned = false;      // Coder selected?
    var awaitActive = false;      // a cli_await is in flight?

    // ---- the Coder terminal's own lines ----------------------------------------
    var GREETING = 'Hi! How can I help you!';
    var pendingHistory = null;    // a reopened chat's rows, waiting for its terminal (cliCoderHistory)
    var runEnded = true;          // the latest run's ending (answer / stop) is already printed
    var runChat = null;           // the chat a running command was sent in
    // Coder mode's question to you (cliCoderAsk): the card whose run waits for your answer,
    // and a choice's question, kept back while the pop-up shows it: it goes into the chat
    // with your answer (askOver), as the pop-up's goes up into the ask box.
    var askCard = null, heldAsk = '';

    // Your message as the chat's bubble: its text in .cc-user-text, the part that
    // scrolls once it is longer than four lines (coder_card.css).
    function esc(t) {
        return String(t).replace(/[&<>"]/g, function (c) { return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]; });
    }
    function printUser(card, text) {
        card.print('<div class="cc-user-text">' + esc(text) + '</div>', 'cc-user', 'html');
    }

    // The question is over (answered, or the run stopped): a choice's question goes into the
    // chat now, then your answer, if one came. Gives the card whose run waited for it.
    function askOver(answer, card) {
        var waited = askCard;
        card = card || waited;
        askCard = null;
        if (card && heldAsk) card.print(heldAsk, 'cc-answer cc-fresh md', 'typehtml');
        heldAsk = '';
        if (card && answer) printUser(card, answer);
        return waited;
    }
    // The question a run was left on (its chat's last, waiting): the last one, with no answer.
    function leftAsk(x) {
        var asks = (x && x.status === 'waiting' && Array.isArray(x.asks)) ? x.asks : [];
        var a = asks[asks.length - 1];
        return (a && a.answer_html == null && a.answer_text == null) ? a : null;
    }

    // A fresh chat says hello on its live line, written there at once (owner,
    // 2026-12-14: "instant on code, just the bot lands").
    function greet(card) {
        if (card && card.hello) card.hello(GREETING);
    }

    // The Coder card on screen: the running one, else the waiting one.
    function liveCoderCard() {
        var found = null;
        cards.forEach(function (k) { if (!found && isCoderCard(k)) found = k; });
        return found || idleCard;
    }

    // The run's answer (or why it ended): the run's bot beside the box hands over to it
    // (coder_card.js botToAnswer), the answer's own bot unseen until then. A run that
    // never started (an error, Stop first) while the mode's bot by the left bar still
    // waits for it: that one goes back behind the bar and the run's bot comes in beside the
    // box the same way, then hands over. No bot at all: the room the box kept for one goes.
    function printRunAnswer(card, text, cls, mode) {
        if (card.botIn && !card.botOn() && window.modeBot && window.modeBot.ready('coder')) card.botIn();
        var bot = !!(card.botOn && card.botOn());
        card.print(text, cls + (bot ? ' cc-bot-wait' : ''), mode);
        if (bot) card.botToAnswer();
        else if (card.botEnd) card.botEnd();
    }

    // A reopened chat: each run's request as your message, its questions to you and your
    // answers (Coder mode's ask_user, user_choice), and its done message as the answer
    // under them (Markdown already rendered by markdown.py), all at once. None: hello.
    // The question the chat's last run was left on is asked again (chat.js -> cliCoderAsk):
    // a choice's in the pop-up, so not here; ask_user's here, the chat box open for the
    // answer. That run has no ending of its own: the answer is the next request.
    function fillHistory(card, rows) {
        if (!card || !card.clear) return;
        card.clear();
        if (!rows || !rows.length) { greet(card); return; }
        rows.forEach(function (x, i) {
            x = x || {};
            if (x.task) printUser(card, x.task);
            var left = i === rows.length - 1 ? leftAsk(x) : null;
            (Array.isArray(x.asks) ? x.asks : []).forEach(function (a) {
                if (!a || (a === left && (a.options_html || []).length)) return;
                if (a.question_html) card.print(String(a.question_html), 'cc-answer md', 'html');
                if (a.answer_html != null) card.print('<div class="cc-user-text">' + a.answer_html + '</div>', 'cc-user', 'html');
                else if (a.answer_text != null) printUser(card, a.answer_text);
            });
            if (left) return;
            var answer = x.answer_html || x.done_html;
            var cls = 'cc-answer' + ((x.status || 'success') === 'success' ? '' : ' is-ended');
            if (answer) card.print(String(answer), cls + ' md', 'html');
            else if (x.done_message) card.print(String(x.done_message), cls, 'instant');
        });
    }

    // The run's answer under your message: its done message, or why it ended, typed in
    // letter by letter (its markdown kept) while the chat follows it down.
    function printAnswer(card, status, summary, summaryHtml) {
        if (!card || !card.print) return;
        var ended = status !== 'complete';
        var cls = 'cc-answer cc-fresh' + (ended ? ' is-ended' : '');
        if (summaryHtml) printRunAnswer(card, String(summaryHtml), cls + ' md', 'typehtml');
        else if (summary) printRunAnswer(card, String(summary), cls, 'type');
        else if (status === 'stopped') printRunAnswer(card, 'Stopped.', 'cc-answer cc-fresh is-ended', 'type');
        else if (status === 'complete') printRunAnswer(card, 'Done.', cls, 'type');
    }

    // The waiting terminal: a normal coder card that's simply never fed any
    // events, so it sits there as an empty `>` prompt with its blinking cursor.
    // It keeps the mode looking like a terminal instead of a blank panel; a real
    // run swaps it out, and it comes back when the run ends.
    //
    // TERMINAL ONLY — the card's chainEl / trackEl are deliberately NOT passed to
    // buildUnit, so "Tool response" and "tracking progress" don't exist until a
    // real run mounts its own card and has something to put in them.
    function mountIdle() {
        var c = getContainer();
        if (!c || idleCard || cards.size || !window.CliCoderCard) return;
        // idle:true — don't start the opening phase; mountAgent's promotion calls begin().
        var opts = cardOpts();
        opts.idle = true;
        idleCard = window.CliCoderCard.create('', opts);
        var unit = buildUnit({ el: idleCard.el });
        unit.classList.add('cc-idle');
        idleCard._unit = unit;
        c.appendChild(unit);
        if (coderPinned) {
            if (pendingHistory) { fillHistory(idleCard, pendingHistory); pendingHistory = null; }
            else greet(idleCard);
        }
    }

    function unmountIdle() {
        if (!idleCard) return;
        if (idleCard.dispose) idleCard.dispose();
        if (idleCard._unit && idleCard._unit.parentNode) {
            idleCard._unit.parentNode.removeChild(idleCard._unit);
        }
        idleCard = null;
    }

    function syncCoderStage() {
        var wrap = document.getElementById('agentModeWrap');
        coderPinned = !!wrap && wrap.dataset.mode === 'coder';
        // Coder re-lays-out the stage: the chat with its terminal box filling the
        // frame (cli_stage.css, coder_card.css).
        // Dispatched-coder runs in the other modes keep the left | center | right columns.
        document.body.classList.toggle('cli-coder', coderPinned);
        if (coderPinned) {
            injectPanel();
            document.body.classList.add('cli-stage');
            mountIdle();
            // "Made to do…" stays as it is: it is in every new chat (owner, 2026-12-14).
        } else {
            pendingHistory = null;        // the chat they were for is not the one open now
            unmountIdle();
            document.body.classList.remove('cli-typing');   // no prompt outside Coder
            // left Coder — but never yank the stage out from under a live run's card
            // (an empty one would just hide the chat: Computer use's coders are boxes in it)
            if (!awaitActive || !cards.size) document.body.classList.remove('cli-stage');
        }
    }

    function installHooks() {
        injectPanel();

        // Slide the panel in / out. The chat box is untouched (no .cli-mode).
        // Computer use: the coders waited on are boxes in the chat (mountBox), which stays.
        window.cliAwaitStart = function (reason) {
            if (!coderPinned && window.subAgents) return;
            injectPanel();
            awaitActive = true;
            // a stale end-of-run wipe from the LAST run must not fire into this one
            clearTimeout(clearTimer); clearTimer = null;
            document.body.classList.add('cli-stage');
        };
        window.cliAwaitEnd = function () {
            // Coder: a run's own await_end always comes after its task_end (which
            // demotes its card; the backend's teardown sends both, in that order). One
            // that finds a card still live is a stopped run's, arriving late after you
            // sent the next message: that run goes on.
            if (coderPinned && cards.size) return;
            // Computer use's own wait had no stage (a Coder run's, still going after another
            // chat was opened, ends its stage as before)
            if (!coderPinned && !awaitActive && window.subAgents) return;
            awaitActive = false;
            if (!coderPinned) document.body.classList.remove('cli-stage');
            clearTimeout(clearTimer);
            clearTimer = setTimeout(clearAll, 600);   // clear cards after the slide-down finishes
        };

        // agent_mode.js paints the picker's data-mode BEFORE dispatching either
        // event, so reading it back here is always current.
        document.addEventListener('agentmode:ready', syncCoderStage);
        document.addEventListener('agentmode:changed', syncCoderStage);
        // agentmode:set is SILENT by contract (no agentmode:changed — ios_session
        // must not react), but the stage still has to follow it: New chat resets
        // the picker to Computer use this way, and the pinned Coder terminal must
        // slide away with it. Deferred one tick so the read never depends on which
        // 'agentmode:set' listener runs first (this one or agent_mode's set handler
        // that paints dataset.mode); the timeout lets agent_mode paint first.
        document.addEventListener('agentmode:set', function () { setTimeout(syncCoderStage, 0); });
        // Coder, in Manual: the whole PANEL is the terminal — clicking
        // anywhere on it (the empty space around/below the card included) puts
        // you at the prompt, not just the thin `>` line. Clicks on the card
        // itself are handled by the card's own click-to-focus; this covers the
        // rest of the stage. In Auto a click does nothing: only the chat box's
        // pill turns it to Manual.
        // Guards: user-mode terminal only (idleCard set — never over a running
        // agent), and a completed text selection stays a selection.
        // Same click-vs-drag rule as the card's own handler: pointer travel and
        // double-clicks mean "selecting", anything else focuses — a stale page
        // selection must never swallow the click (it used to make the terminal
        // feel randomly dead on user-select:none spots).
        var stageDownX = 0, stageDownY = 0;
        document.addEventListener('mousedown', function (e) { stageDownX = e.clientX; stageDownY = e.clientY; });
        document.addEventListener('click', function (e) {
            if (!coderPinned || !idleCard || !idleCard.el) return;
            // Only in Manual: the pill switches to it, never a click (owner, 2026-10-17).
            var pill = document.getElementById('agentModeWrap');
            if (!pill || pill.dataset.shellInput !== 'manual') return;
            var t = e.target;
            if (!t || !t.closest || !t.closest('#cliContainer')) return;
            if (idleCard.el.contains(t)) return;   // the card's own handler owns this click
            if (e.detail > 1) return;                                                    // dbl/triple = select
            if (Math.abs(e.clientX - stageDownX) > 4 || Math.abs(e.clientY - stageDownY) > 4) return;  // drag
            if (idleCard.el._focusPrompt) idleCard.el._focusPrompt();
        });
        // New chat = a NEW terminal. chat.js resets the main chat UI, but the
        // Coder stage owns its own panel — without this, the old terminal's
        // scrollback, prompt path and typing state all survived into the "fresh"
        // chat. Tear everything down and mount a brand-new idle terminal, which
        // greets. (clearAll can't be reused here: it never wipes the terminal in
        // Coder.)
        document.addEventListener('chat:new', function () {
            pendingHistory = null;                         // fresh chat — nothing to fill in
            runChat = null;
            askCard = null;                                // a question waiting went with the old chat
            heldAsk = '';
            boxes.clear(); boxSubagents.clear();             // the coders' boxes went with the old chat
            if (!coderPinned) {
                // a Coder run's card still on the stage belongs to the old chat (a
                // Computer use coder's is left alone)
                Array.from(cards.keys()).forEach(function (id) { if (isCoderCard(cards.get(id))) unmountAgent(id); });
                runEnded = true;
                return;
            }
            var c = getContainer();
            // any live run's backend UI pushes were already invalidated by
            // /api/new-chat; its cards go with the old chat, stale events for
            // dead task ids are simply dropped by the cli* handlers
            cards.forEach(function (card) { if (card && card.dispose) card.dispose(); });
            cards.clear();
            queue.length = 0;
            subagentParent.clear();
            runEnded = true;
            clearTimeout(clearTimer); clearTimer = null;   // no deferred wipe into the new terminal
            document.body.classList.remove('cli-typing');
            unmountIdle();
            if (c) { c.innerHTML = ''; c.classList.remove('n2', 'n3'); }
            mountIdle();                                   // brand-new bare `>_` terminal
        });
        // ...and another chat opened (sub_agents.js cleared the boxes with the live turn)
        document.addEventListener('chat:opened', function () { boxes.clear(); boxSubagents.clear(); });
        syncCoderStage();   // the picker's 'agentmode:ready' fired before these hooks went in

        // A coder agent starts → mount it if a slot is free, else queue it. Up to 2 show at once;
        // the rest wait FIFO. Bare "[minion] " task_starts are ignored. Computer use: its box
        // in the chat instead (mountBox; agentId is its sub-agent registry id).
        window.cliTaskStart = function (taskId, desc, agentId) {
            if (typeof desc === 'string' && desc.indexOf('[minion] ') === 0) return;
            if (!coderPinned && window.subAgents) { mountBox(taskId, desc, agentId); return; }
            if (cards.has(taskId)) return;                                   // already visible
            for (var i = 0; i < queue.length; i++) if (queue[i].taskId === taskId) return;  // already queued
            if (cards.size < MAX_VISIBLE) mountAgent(taskId, desc);
            else queue.push({ taskId: taskId, desc: desc });
        };
        window.cliTaskLine = function (taskId, line, stream) {
            var card = boxes.get(taskId) || cards.get(taskId);   // queued (unmounted) agents' lines are dropped until shown
            if (card) card.setLine(line);
        };
        // Todos are handled internally by the agent and NOT rendered as a checklist. The
        // card swallows them in every mode except Coder, where the terminal is the
        // full transcript and setTodo() streams the list into it.
        window.cliTaskTodo = function (taskId, payload) {
            var card = boxes.get(taskId) || cards.get(taskId);   // (a box has no todo column)
            if (card && card.setTodo) card.setTodo(payload);
        };
        window.cliTaskEnd = function (taskId, status, summary, summaryHtml) {
            // Computer use: its box stops where it is and closes (sub_agents.js disposes the
            // card once it is gone)
            var box = boxes.get(taskId);
            if (box) {
                dropBox(taskId);
                box.finish();
                if (window.subAgents) window.subAgents.endCoder(taskId);
                return;
            }
            if (cards.has(taskId)) {
                // Coder: the run's answer under its lines, then the terminal waits for
                // the next run with all of it still there (it is the chat's).
                if (coderPinned) {
                    var ended = cards.get(taskId);
                    if (askCard && askCard === ended) askOver('');   // its question, never answered
                    // only the run your message on screen started answers here (another
                    // chat's run, or a Computer use coder, just goes back to waiting)
                    if (isCoderCard(ended) && !runEnded) printAnswer(ended, status, summary, summaryHtml);
                    demote(taskId);
                    return;
                }
                unmountAgent(taskId);                                  // instant vanish + pull next queued
                return;
            }
            // finished before it was ever shown → just drop it from the queue
            for (var i = 0; i < queue.length; i++) if (queue[i].taskId === taskId) { queue.splice(i, 1); break; }
        };

        window.cliSubagentStart = function (parentId, taskId, query) {
            var box = boxes.get(parentId);           // a Computer use coder's box: its bot in there
            if (box) { boxSubagents.set(taskId, parentId); box.addSubagent(taskId, query); return; }
            var card = cards.get(parentId);
            if (!card) return;
            subagentParent.set(taskId, parentId);
            card.addSubagent(taskId, query);            // Coder: its bot in the box too
        };
        window.cliSubagentLine = function (taskId, line, stream) {
            var box = boxes.get(boxSubagents.get(taskId));
            if (box) { box.setSubagentLine(taskId, line); return; }
            var parent = subagentParent.get(taskId);
            var card = (parent != null) ? cards.get(parent) : null;
            if (card) card.setSubagentLine(taskId, line);
        };
        window.cliSubagentEnd = function (taskId, status, summary) {
            var box = boxes.get(boxSubagents.get(taskId));
            if (box) { box.endSubagent(taskId, status); return; }
            var parent = subagentParent.get(taskId);
            var card = (parent != null) ? cards.get(parent) : null;
            if (card) card.endSubagent(taskId, status);
        };

        // Stage-level message straight onto the terminal. In Coder the four zones
        // that normally carry errors (milestone stream et al.) are hidden, so a run that
        // fails before producing any output would otherwise read as "nothing happened".
        function currentCard() {
            if (idleCard) return idleCard;
            var first = cards.values().next();
            return first && first.value;
        }

        window.cliCoderNote = function (text, chatId) {
            // A late run-end note carries its CHAT id — if the user has since
            // opened a DIFFERENT chat, that outcome belongs to the other chat's
            // terminal, not the one on screen: drop it. (A New chat needs no
            // guard here — /api/new-chat already invalidates the run's pushes.)
            if (chatId && window.currentSessionId && String(window.currentSessionId) !== String(chatId)) return;
            // Coder: a run that ended without an answer of its own (it never got
            // going, or the send itself failed) says why, once, as its answer, without
            // the note's leading mark. One that printed its ending already is done.
            if (coderPinned) {
                if (runEnded) return;
                runEnded = true;
                var ended = currentCard();
                if (ended && ended.print) printRunAnswer(ended, String(text || '').replace(/^\W+/, ''), 'cc-answer cc-fresh is-ended', 'type');
                return;
            }
            var card = currentCard();
            if (card && card.note) card.note(text);
        };

        // Reopened coder chat: chat.js hands us the chat's exchanges ({task,
        // done_message, status, done_html} per run). The terminal shows them: each
        // request as a command line, its answer under it. State-based, so it works
        // whichever order it lands in relative to the silent agentmode:set that
        // re-pins the stage (mountIdle fills a terminal made after it). A run going
        // in this terminal is left as it is.
        window.cliCoderHistory = function (exchanges) {
            var rows = Array.isArray(exchanges) ? exchanges : [];
            askCard = null;                               // a question of the chat left is not this chat's
            heldAsk = '';
            if (cards.size) {
                // a run is going: its own chat keeps it as it is; another chat's rows
                // wait for its end, then take a fresh terminal (demote)
                var other = String(window.currentSessionId || '') !== String(runChat || '');
                pendingHistory = other ? rows : null;
                return;
            }
            runEnded = true;
            // the user asked to SEE a chat: the prompt lets go (the pill says Auto)
            if (idleCard && idleCard.leaveTyping) idleCard.leaveTyping();
            if (idleCard) { pendingHistory = null; fillHistory(idleCard, rows); }
            else pendingHistory = rows;
        };

        // Coder mode's question (ask_user, user_choice: ui/service.py start_coder ask_coder),
        // asked as the browser agent's are (popup.tsx showUserChoice): a choice in the pop-up
        // above the chat box, its question kept back till it is answered; ask_user's question
        // in the chat at once, the chat box open for the answer (chat_input.js chatAnswerOpen).
        // Meanwhile the run's live line says it waits for your reply (coder_card.js askWait),
        // with no time limit. `saved`: a reopened chat's run was left on it (chat.js): no run
        // waits, the answer is the chat's next request (cliCoderSend), and ask_user's question
        // is in the chat already (fillHistory).
        window.cliCoderAsk = function (box) {
            box = box || {};
            var options = (Array.isArray(box.options) ? box.options : []).filter(function (o) { return String(o || '').trim() !== ''; });
            var question = String(box.question || '');
            var card = (coderPinned && !box.saved && !runEnded) ? liveCoderCard() : null;
            askOver('');                                   // one question at a time
            if (options.length) heldAsk = question;
            if (card) {
                askCard = card;
                if (!options.length && question.trim()) card.print(question, 'cc-answer cc-fresh md', 'typehtml');
                if (card.askWait) card.askWait(true);
            }
            if (window.showUserChoice) window.showUserChoice(box);
        };
        // Your answer, from the pop-up (popup.tsx 'userchoice:submit') or sent from the chat
        // box (chat_input.js sendAnswer): under the question, and the run goes on.
        function answered(text) {
            var card = askOver(String(text || '').trim());
            if (card && card.askWait) card.askWait(false);
            if (card && card.toEnd) card.toEnd();
        }
        document.addEventListener('userchoice:submit', function (e) { if (askCard) answered((e.detail || {}).text); });
        window.cliCoderAnswer = function (text) { if (askCard) answered(text); };

        // Coder: your message, the chat's next line the moment you send it
        // (chat_input.js); its run follows under it.
        window.cliCoderSend = function (text) {
            if (!coderPinned) return;
            runEnded = false;
            runChat = window.currentSessionId || null;
            var card = currentCard();
            if (!card) return;
            if (card.leaveTyping) card.leaveTyping();
            askOver('', card);                         // a reopened chat's choice (cliCoderAsk): its question, then this
            if (card.print && String(text || '').trim()) printUser(card, text);
            if (card.botReserve) card.botReserve();    // room for the run's bot, before it comes
            if (card.toEnd) card.toEnd();              // the chat glides down to it
        };

        // Coder: the run just started (chat_input.js). A brand-new chat only gets its
        // id now, from the backend: the run is that chat's.
        window.cliCoderStarted = function (id) {
            if (runChat == null && !runEnded && id) runChat = id;
            // the run's bot beside the box now (in a fresh chat it comes in from its left), whichever
            // comes first: this or the run's card (mountAgent)
            if (!coderPinned || runEnded) return;
            var card = liveCoderCard();
            if (card && card.botIn) card.botIn();
        };

        // Coder: Stop (chat_input.js). The run says so and the terminal is yours
        // again at once; the run's own late end finds no card.
        window.cliCoderStop = function () {
            if (!coderPinned) return;
            askOver('');                               // a question it waited on, never answered
            var ids = Array.from(cards.keys());
            if (!ids.length) {
                if (runEnded) return;
                runEnded = true;
                var waiting = currentCard();
                if (waiting && waiting.print) printRunAnswer(waiting, 'Stopped.', 'cc-answer cc-fresh is-ended', 'type');
                return;
            }
            ids.forEach(function (id) {
                var card = cards.get(id);
                if (isCoderCard(card)) printRunAnswer(card, 'Stopped.', 'cc-answer cc-fresh is-ended', 'type');
                demote(id);
            });
        };

        // The chat box's Auto / Manual pill (agent_mode.js). Manual: the live line's
        // prompt is yours (you type the commands). Auto: the agent's again.
        document.addEventListener('shellinput:changed', function (e) {
            var manual = ((e.detail || {}).mode === 'manual');
            if (!coderPinned || !idleCard) return;
            if (!manual) { if (idleCard.leaveTyping) idleCard.leaveTyping(); return; }
            var cmd = idleCard.el && idleCard.el.querySelector('.cc-cmd');
            if (idleCard.el && idleCard.el._focusPrompt && document.activeElement !== cmd) idleCard.el._focusPrompt();
        });

        // Live output from a HAND-TYPED command (service.py's _ManualTerminal). Lines
        // arrive in small batches while the process runs — that's what makes `ping`
        // scroll live instead of appearing only once it dies.
        window.shellTermLines = function (payload) {
            var lines;
            try { lines = JSON.parse(payload); } catch (e) { return; }
            var card = currentCard();
            if (!card || !card.note || !lines) return;
            lines.forEach(function (l) { card.note(l); });
        };
        window.shellTermEnd = function (code) {
            if (window.CliCoderCard && window.CliCoderCard.termIdle) window.CliCoderCard.termIdle();
            var card = currentCard();
            if (card && card.termEnd) card.termEnd(code);
        };

        window.cliPillWebLoadingStart = function (taskId) { var c = boxes.get(taskId) || cards.get(taskId); if (c) c.setWeb(true); };
        window.cliPillWebLoadingEnd = function (taskId) { var c = boxes.get(taskId) || cards.get(taskId); if (c) c.setWeb(false); };
    }

    function schedule() { setTimeout(installHooks, 0); }
    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', schedule);
    } else {
        schedule();
    }
})();
