// Chat input component — wires the bottom text box (chat_input.tsx: the output /
// cli / agent-activated strip areas + the input bar with its textarea and the
// stop-agent orb, in #chatWrapper): auto-resize, Enter-to-send and the stop
// button. Same self-contained wire-on-ready pattern as chat/chat.js and the
// container/* zones.
//
// Shared app state stays owned by script.js and is read through a tiny window
// interface so this file never holds a second copy:
//   • window.getModelSelection() -> { provider, model }  (live selection)
//   • window.stopStreaming()                              (cancel agent-text stream)
// Every one of those is only called at user-event time (Enter / send / stop click),
// long after script.js has defined them — so script order doesn't matter.
//
// Two orb iframes are overlaid in the toolbar's slot and crossfaded (CSS, keyed off
// .chat-input.agent-active): the grey send orb (send_button.html) idle, the glowing
// stop orb (pc_button.html) while running. Enter and the send orb's 'sendbtn:clicked'
// message both call startAgent(); restoreIdle() is the single teardown, also exposed
// as window.chatInputRestoreIdle so script.js's agentComplete() can morph back to idle.
(function () {
    'use strict';

    // Wire the text box: auto-resize, send (Enter / orb), stop button.
    function wireChatInput(root) {
        const chatInput = (root || document).querySelector('.chat-input');
        if (!chatInput) return;

        // Orb iframes overlaid in the toolbar slot (queried by id; DOM is stable).
        const getSendFrame = () => document.getElementById('sendBtnFrame');
        const getStopFrame = () => document.getElementById('stopBtnFrame');

        // Auto-grow the textarea between its CSS min-height (~2 lines) and the 150px cap.
        // The text now runs full width, so a plain scrollHeight measure is enough — the
        // old compact/expanded mirror machinery is gone. Skipped while a run is active:
        // the box collapses to the slim bar via CSS, so don't pin an inline height.
        const adjustHeight = () => {
            if (chatInput.classList.contains('agent-active')) { chatInput.style.height = ''; return; }
            // Empty box: no inline pin — the CSS idle height rules. Pinning a
            // measured px here (e.g. from restoreIdle, while the collapse
            // transition is still settling) came out a few px tall and snapped
            // down on the next interaction — the visible top-edge jerk.
            if (!chatInput.value) { chatInput.style.height = ''; return; }
            chatInput.style.height = 'auto';
            const cs = getComputedStyle(chatInput);
            const minH = parseFloat(cs.minHeight) || 30;   // floor matches CSS min-height (one line)
            chatInput.style.height = `${Math.min(Math.max(chatInput.scrollHeight, minH), 150)}px`;
        };
        chatInput.addEventListener('input', adjustHeight);
        window.addEventListener('resize', adjustHeight);
        adjustHeight();

        // ask_user's question, or request_access's with no command (popup.tsx
        // showUserChoice): the box opens as
        // when the run is done, and what is sent is the answer to the waiting
        // run (window.sendUserAnswer), then the box locks again: 'live'. A
        // question its run left waiting, asked again in a reopened chat
        // (chatAskSaved): what is sent is the chat's next request: 'saved'.
        let answering = false;

        // Meanwhile the box's inner glow breathes, as an iPhone's pairing breathes
        // its own (ios_session.js): the rest frame is the steady Browser glow
        // (agent_mode.css; so it breathes in Browser mode only), and a stop lets the
        // breath in flight end on it, so the glow settles with no snap.
        const ASK_BREATHE_MS = 1800;
        const ASK_GLOW_REST = '0 2px 10px rgba(0,0,0,0.05), ' +
            'inset 0 14px 28px -16px rgba(176,240,92,0.34), ' +
            'inset 14px 0 28px -16px rgba(176,240,92,0.20), ' +
            'inset 0 -14px 28px -16px rgba(106,204,74,0.30), ' +
            'inset -14px 0 28px -16px rgba(106,204,74,0.20)';
        const ASK_GLOW_PEAK = '0 2px 10px rgba(0,0,0,0.05), ' +
            'inset 0 16px 32px -12px rgba(176,240,92,0.58), ' +
            'inset 16px 0 32px -12px rgba(176,240,92,0.34), ' +
            'inset 0 -16px 32px -12px rgba(106,204,74,0.51), ' +
            'inset -16px 0 32px -12px rgba(106,204,74,0.34)';
        let askGlow = null;
        function askGlowStart() {
            const box = chatInput.closest('.input-area-wrapper');
            if (!box || !box.animate || askGlow) return;
            askGlow = box.animate(
                [{ boxShadow: ASK_GLOW_REST }, { boxShadow: ASK_GLOW_PEAK }, { boxShadow: ASK_GLOW_REST }],
                { duration: ASK_BREATHE_MS, iterations: Infinity, easing: 'ease-in-out' }
            );
        }
        function askGlowStop(graceful) {
            const anim = askGlow;
            askGlow = null;
            if (!anim) return;
            if (!graceful) { anim.cancel(); return; }
            try {
                const cycles = Math.max(1, Math.ceil((anim.currentTime || 1) / ASK_BREATHE_MS));
                anim.effect.updateTiming({ iterations: cycles });
                anim.onfinish = () => anim.cancel();
            } catch (e) {
                anim.cancel();
            }
        }

        // The live turn meanwhile (run_reply.css .ask-wait): its screen and tool
        // chain go and a bubble beside the bot says it waits for the reply; the
        // chat goes down to it (chat_scroll.js keepAsk).
        function askWait(on) {
            const live = document.getElementById('liveTurn');
            if (live) live.classList.toggle('ask-wait', on);
        }

        window.chatAnswerOpen = (saved) => {
            answering = saved ? 'saved' : 'live';
            // The breath's frames are Browser's glow: in Computer use (a question
            // of request_access on the Agent screen) the box keeps its own glow.
            const answerMode = document.getElementById('agentModeWrap');
            if (!answerMode || answerMode.dataset.mode === 'browser') askGlowStart();
            askWait(true);
            chatInput.disabled = false;
            chatInput.classList.remove('agent-active');
            const sendBtnFrame = getSendFrame();
            const stopBtnFrame = getStopFrame();
            if (sendBtnFrame) sendBtnFrame.contentWindow.postMessage('sendbtn:show', '*');
            if (stopBtnFrame) {
                stopBtnFrame.contentWindow.postMessage('pcbtn:vanish', '*');
                stopBtnFrame.classList.remove('active');
            }
            const agentStrip = document.getElementById('agentResponseStrip');
            if (agentStrip) agentStrip.classList.remove('active');
            adjustHeight();
            chatInput.focus();
        };
        // A chat reopened on a question its run left waiting (chat.js): it asks
        // again as it did live, the bot with the waiting bubble beside it. A
        // choice or an approval (`ask`, with its options: service.py
        // _render_exchange_html) in the pop-up again, an approval with its
        // command and on the Agent screen it was asked on; ask_user's question
        // with the box open and glowing. The answer is the chat's next request
        // (chatSendSaved for the pop-up).
        window.chatAskSaved = (html, bot, ask) => {
            if (bot && window.chainBot) {
                window.chainBot.reserve();
                window.chainBot.enter(bot);
            }
            if (!window.showUserChoice) return;
            const options = (ask && Array.isArray(ask.options_html)) ? ask.options_html : [];
            if (options.length) {
                if (ask.approve && window.agentControlSet) window.agentControlSet('agent_screen');
                window.showUserChoice({
                    question: ask.approve ? (ask.reason_html || '') : (ask.question_html || html),
                    options: options,
                    approve: !!ask.approve,
                    command: ask.approve ? String(ask.command || '') : '',
                    saved: true,
                });
                return;
            }
            window.showUserChoice({ question: html, options: [], saved: true });
        };
        // A saved question's answer picked in the pop-up (popup.tsx): the chat's
        // next request, sent as if typed here, the box's own words left as they
        // are. `approved`: the command a saved approval said Yes to, which that
        // run then does not ask about again (service.py ask_in_page). False when
        // it cannot be sent now (no model picked yet...): the pop-up stays.
        window.chatSendSaved = (text, approved) => startAgent({ text: text, approved: approved || '' });
        function sendAnswer() {
            const text = chatInput.value.trim();
            if (!text || !window.sendUserAnswer) return;
            answering = false;
            askGlowStop(true);
            askWait(false);
            window.sendUserAnswer(text);
            // Coder: the answer under its question in the terminal's chat (cli_stage.js)
            if (window.cliCoderAnswer) window.cliCoderAnswer(text);
            chatInput.value = '';
            chatInput.disabled = true;
            chatInput.classList.add('agent-active');
            adjustHeight();
            const sendBtnFrame = getSendFrame();
            const stopBtnFrame = getStopFrame();
            if (sendBtnFrame) sendBtnFrame.contentWindow.postMessage('sendbtn:hide', '*');
            if (stopBtnFrame) {
                stopBtnFrame.classList.add('active');
                stopBtnFrame.contentWindow.postMessage('pcbtn:show', '*');
            }
            const agentStrip = document.getElementById('agentResponseStrip');
            if (agentStrip) agentStrip.classList.add('active');
            // The screen and the chain are back, taller than the bubble, and the
            // answer slides in above them: the chat keeps them in view meanwhile.
            if (window.chatScroll && window.chatScroll.keepEnd) window.chatScroll.keepEnd(700);
        }

        // The agent strip's thinking orb (thinking_orb/thinking_orb.js): it moves
        // only while the strip shows, and holds still (no frame loop) while hidden.
        const strip = (root || document).querySelector('#agentResponseStrip');
        const orbCanvas = strip && strip.querySelector('.agent-orb');
        if (orbCanvas && window.ThinkingOrb) {
            const orb = window.ThinkingOrb(orbCanvas, { size: 20, theme: 'light', paused: true });
            let orbOn = false;
            new MutationObserver(() => {
                const on = strip.classList.contains('active');
                if (on !== orbOn) { orbOn = on; orb.update({ paused: !on }); }
            }).observe(strip, { attributes: true, attributeFilter: ['class'] });
        }

        // Start the agent. Shared by Enter and the send orb's 'sendbtn:clicked' message.
        // Guard mirrors the old Enter behaviour: needs a message + a live provider/model.
        // `saved`: a saved question's answer from the pop-up (chatSendSaved),
        // {text, approved}, sent in place of the box's words. Returns whether
        // it was sent.
        function startAgent(saved) {
            // The run is waiting on ask_user: this message is its answer.
            if (answering === 'live' && !saved) {
                sendAnswer();
                return false;
            }
            // A phone pairing, or not paired yet, holds the box read only
            // (ios_session.js, android_session.js): nothing is sent till it is.
            if (chatInput.readOnly) return false;
            const message = saved ? String(saved.text || '').trim() : chatInput.value.trim();
            // Live (provider, model) selection lives in script.js (Settings writes it).
            const sel = window.getModelSelection ? window.getModelSelection() : {};
            if (!message || !sel.provider || !sel.model) return false;

            // Agent mode at send time from the picker's DOM mirror (#agentModeWrap
            // data-mode/data-sub — correct even before interaction or after reverts).
            const modeWrap = document.getElementById('agentModeWrap');
            const agentMode = (modeWrap && modeWrap.dataset.mode) || 'computer';
            const agentSub = (modeWrap && modeWrap.dataset.sub !== 'none') ? modeWrap.dataset.sub : null;
            // Mobile use with no device picked yet (e.g. a reopened mobile chat
            // before re-pairing) — the user must select iOS/Android first.
            if (agentMode === 'mobile' && !agentSub) return false;
            // Coder on Manual: the terminal is the input, not this box (agent_mode.js).
            if (agentMode === 'coder' && modeWrap.dataset.shellInput === 'manual') return false;

            // A question its run left waiting (chatAskSaved): this message is
            // the chat's next request, and the turn with the question stays above.
            if (answering === 'saved') {
                answering = false;
                askGlowStop(true);
                askWait(false);
            }

            const run = beginRun(message, agentMode, agentSub, '');

            // Coder bypasses the main agent: the task goes STRAIGHT to the
            // coder agent (backend: run_coder_task in service.py) and the CLI
            // stage is the UI it drives — but it IS a chat like the other modes:
            // the backend mints/continues the session, seeds the coder with the
            // chat's saved conversation, drives the memory bar, and returns
            // session_id below. The composer, stop orb and completion teardown
            // are shared between both endpoints.
            const endpoint = (agentMode === 'coder') ? '/api/start-coder' : '/api/start-agent';
            // Coder: your command is the terminal's next line at once (cli_stage.js).
            if (agentMode === 'coder' && window.cliCoderSend) window.cliCoderSend(message);

            fetch(endpoint, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                // session_id threads the active chat: null/"new" => fresh start,
                // an existing id => continue that saved session (agent resumes).
                body: JSON.stringify({
                    provider: sel.provider,
                    model: sel.model,
                    task: message,
                    session_id: window.currentSessionId || null,
                    mode: agentMode,
                    // The picker's sub-option: Mobile use's device (ios/android),
                    // Computer use's thispc or daisy (Daisy chain: the phone
                    // sub-agents are reachable), sent the same way.
                    os: (agentMode === 'mobile' || agentMode === 'computer') ? agentSub : null,
                    // ⚡/✨ toggle state lives only in the .quality class (read live at send)
                    speed: (flipToggle && !flipToggle.classList.contains('quality')) ? 'fast' : 'quality',
                    // The Thinking drop-up's level for this model (script.js); the
                    // backend runs every other model on its lowest.
                    thinking: window.getThinkingPick ? window.getThinkingPick() : null,
                    // The strip's picker (strip_picker.js), each in the mode it shows in.
                    // Computer use: Agent screen runs on a desktop of its own, Full
                    // control on the user's screen.
                    control: (agentMode === 'computer' && window.agentControl) ? window.agentControl() : 'full',
                    // Browser: Headless runs Chrome with no window.
                    headless: !!(agentMode === 'browser' && window.agentHeadless && window.agentHeadless()),
                    // Mobile use: 'hardware' (the paired phone) or 'simulation'.
                    device: (agentMode === 'mobile' && window.agentDevice) ? window.agentDevice() : 'hardware',
                    // A saved approval's Yes: its command (service.py ask_in_page).
                    approved_command: (saved && saved.approved) || ''
                })
            })
            .then(response => response.json())
            .then(data => {
                if (data.status === 'started') {
                    // box is collapsed; restored on teardown. A saved answer came
                    // from the pop-up: the box's own words stay.
                    if (!saved) chatInput.value = '';
                    runStarted(data, run);
                } else if (data.error) {
                    const agentText = document.getElementById('agentText');
                    agentText.textContent = `Error: ${data.error}`;
                    // The strip hides at once (restoreIdle), so the turn says why:
                    // Coder in its terminal, any other mode in its reply line, like
                    // Stop's "Stopped." (run_reply.js takes html: this goes in as text).
                    if (agentMode === 'coder') {
                        if (window.cliCoderNote) window.cliCoderNote(`Error: ${data.error}`);
                    } else if (window.showRunReply) {
                        const line = document.createElement('span');
                        line.textContent = `Error: ${data.error}`;
                        window.showRunReply(line.outerHTML, 'error');
                    }
                    restoreIdle();          // roll the orb morph + box back
                }
            })
            .catch(err => {
                console.error('Failed to start agent:', err);
                document.getElementById('agentText').textContent = 'Failed to start agent';
                if (agentMode === 'coder' && window.cliCoderNote) window.cliCoderNote('Failed to start agent');
                restoreIdle();
            })
            .finally(() => {
                // The run never started: the mode's bot, still out for it, goes.
                if (window.modeBot) window.modeBot.drop();
            });
            return true;
        }

        // The page's side of a task that starts: the hero and the mode's bot go,
        // the box collapses behind the strip and the stop orb, the message shows
        // top right like a chat (with where it came from over it when it was not
        // typed here: "sent via: Telegram"), and the chat makes room for the turn.
        // Shared by this box's send and a task sent from elsewhere
        // (window.remoteRunStarted). Returns what runStarted needs.
        function beginRun(message, agentMode, agentSub, via) {
            // The run's own bot: beside the bottom container while it works
            // (chain_bot.js), then beside its reply (run_reply.css). Computer use's, Browser's, or
            // Mobile use's (iOS and Android alike).
            const runBot = (agentMode === 'computer' || agentMode === 'browser') ? agentMode
                : (agentMode === 'mobile') ? 'mobile' : '';
            const replyBot = runBot;
            // Browser needs no sub-option and no gate: service.py routes
            // mode 'browser' to run_pkg 'browser' (the browser agent) and /api/start-agent
            // is the right endpoint for it, same as Computer and Mobile.

            // The moment a task is sent, drop the empty-state hero, and the mode's
            // bot: unless it is this run's bot, then it stays out till the run
            // starts and hands over to the run's bot there (chain_bot.js; Coder:
            // the one beside its terminal box, coder_card.js).
            if (window.hideWelcomeHero) window.hideWelcomeHero();
            const standBot = runBot || (agentMode === 'coder' ? 'coder' : '');
            if (window.modeBot && !window.modeBot.ready(standBot)) window.modeBot.hide();
            // ...and reveal the memory ring (stays shown until a new chat).
            if (window.showMemoryBar) window.showMemoryBar();

            // Like a chat: the turn on screen (message, video, reply) stays,
            // as an earlier turn above this task's (chat_scroll.js), before
            // the live zones are cleared for it below. Not Coder: it keeps
            // its own transcript under the terminal.
            const chatGoesOn = agentMode !== 'coder' && !!window.chatScroll;
            // A reopen still loading must not paint over this task's turn.
            if (window.chatOpenCancel) window.chatOpenCancel();
            // A saved question still in the pop-up (chatAskSaved) goes up into
            // its turn's ask box, unanswered, as the chat keeps it, before that
            // turn moves up; the pop-up slides away.
            if (window.hideUserChoice) window.hideUserChoice();
            const lastTurn = chatGoesOn ? window.chatScroll.archiveLive() : null;

            const agentStrip = document.getElementById('agentResponseStrip');
            const agentText = document.getElementById('agentText');
            const sendBtnFrame = getSendFrame();
            const stopBtnFrame = getStopFrame();

            // A phone's "Device connected" note ends now: agent_mode.js keeps
            // the hint showing at run start and puts it back after the run.
            if (window.iosSession) window.iosSession.settle();
            if (window.androidSession) window.androidSession.settle();
            if (window.daisySession) window.daisySession.settle();

            if (agentStrip) {
                agentStrip.classList.add('active');
                chatInput.disabled = true;
                chatInput.classList.add('agent-active');   // CSS: box locked, same size + orbs crossfade
                adjustHeight();                            // a sent draft's height: one line again
                agentText.textContent = '';                // the strip says "Agent running..."; the agent's live text comes here

                // Morph the orb: fade the grey send orb out, bring the glowing stop orb in.
                if (sendBtnFrame) sendBtnFrame.contentWindow.postMessage('sendbtn:hide', '*');
                if (stopBtnFrame) {
                    stopBtnFrame.classList.add('active');
                    stopBtnFrame.contentWindow.postMessage('pcbtn:show', '*');
                }

                // Hide eyes only, keep glow.
                const welcomeEl = document.getElementById('welcomeOverlay');
                if (welcomeEl) welcomeEl.classList.add('eyes-hidden');

                // Start the live tracking-progress stream (bottom container), then clear the
                // previous run's visual outputs (shared with the New-chat button).
                if (window.trackingProgress) window.trackingProgress.start();
                resetChatUi();
            }
            // The sent message, top right of the main area like a chat.
            if (window.showUserMessage) window.showUserMessage(message, via);
            // Its reply will have the mode's bot beside it (chat_scroll.js); the
            // run's bot will stand there while it runs, its room made now.
            if (chatGoesOn) window.chatScroll.setLiveBot(replyBot);
            // A Computer use run's screen box opens in the shape its
            // screenshots will have, so the first one does not resize it: the
            // last run's (script.js), else this screen's (the agent's may be
            // another display: a Mac's built-in one).
            if (chatGoesOn && replyBot === 'computer') {
                const ar = window.deskScreenAr || (window.screen.height ? window.screen.width / window.screen.height : 0);
                if (ar) window.chatScroll.setLiveShape(ar);
            }
            // A Browser or Mobile use (iOS, Android) run's keeps the box's own 16:10 all along
            // (chat_scroll.css): its screenshots fit inside it (script.js)
            if (chatGoesOn && (replyBot === 'browser' || replyBot === 'mobile')) window.chatScroll.setLiveShape(1.6);
            if (runBot && window.chainBot) window.chainBot.reserve();
            // ...right below the last reply: the chat glides up to this turn.
            if (chatGoesOn) window.chatScroll.toLive(lastTurn);

            return { runBot: runBot, chatGoesOn: chatGoesOn, agentMode: agentMode };
        }

        // Done once the run's Agent screen is up (/api/agent_screen/made), at
        // most 3 s after it is asked.
        function agentScreenMade() {
            return Promise.race([
                fetch('/api/agent_screen/made').then(r => r.json()).catch(() => null),
                new Promise(done => setTimeout(done, 3000)),
            ]);
        }

        // The run is on (the backend said 'started'): adopt its chat and run
        // ids, bring the run's bot in, lock the mode.
        function runStarted(data, run) {
            const runBot = run.runBot, chatGoesOn = run.chatGoesOn, agentMode = run.agentMode;
            // Adopt the backend's session id (a brand-new chat is minted
            // server-side) so the run-end save + future sends target it.
            if (data.session_id) window.currentSessionId = data.session_id;
            // Coder: the run is this chat's (a brand-new one only has its id now)
            if (agentMode === 'coder' && window.cliCoderStarted) window.cliCoderStarted(data.session_id);
            // This run's id: its video finds its turn by it (chat_scroll.js).
            if (chatGoesOn && data.run_id) window.chatScroll.setLive(data.run_id, '');
            // Computer use, Browser, Mobile use: the moving background behind the
            // screen (run_bot.js), and the run's bot comes in at the bottom container.
            // Not when Stop came first (its reply is already up).
            if (runBot && !document.querySelector('#agentContainer.show-reply')) {
                if (window.screenStageStart) window.screenStageStart();
                // On the Agent screen (the backend says so): the
                // tool box is marked LIVE, and a click on that shows that
                // screen big (live_view.js).
                if (window.screenLive) window.screenLive(data.control === 'agent_screen');
                // There the mode's bot hands over to the run's bot once that
                // screen is up (mode_bot.js handOver): macOS adding its display
                // stopped the whole screen for about 0.3 s (measured
                // 2026-12-14), and a move jumps in it.
                if (window.chainBot) window.chainBot.enter(runBot, data.control === 'agent_screen' ? agentScreenMade() : null);
            }
            // First run commits the chat to this mode — lock the picker.
            // Coder included: the lock fires only on a STARTED run (this
            // branch), so merely toggling to Coder never locks — using
            // it does. New chat unlocks, same as the other modes.
            document.dispatchEvent(new CustomEvent('agentmode:lock', { detail: { mode: agentMode } }));
            // Show the just-created chat in the sidebar immediately.
            document.dispatchEvent(new CustomEvent('chats:refresh'));
        }

        // A task that did not come from this box and is running already (the
        // Telegram bot's: service.py start_run_from_telegram): shown as if it
        // had been sent here, with where it came from over the message. info:
        // JSON {task, mode, os, session_id, run_id, via}.
        window.remoteRunStarted = function (info) {
            let d = info;
            try { if (typeof info === 'string') d = JSON.parse(info); } catch (e) { return; }
            if (!d || !d.task) return;
            const mode = d.mode || 'computer';
            // The picker follows the run's mode, silently (agent_mode.js), so
            // the box and the lock agree with it.
            document.dispatchEvent(new CustomEvent('agentmode:set', { detail: { mode: mode } }));
            // The bot's chat is its own: a new one, or the one its last task ran
            // in. When the page shows another chat, that one goes first, as a
            // reopen clears it (chat.js openChat), so its turns do not stand over
            // this one's. The page only: the run just started is left alone.
            if (d.session_id && d.session_id !== window.currentSessionId) {
                if (window.resetChatUi) window.resetChatUi();
                if (window.chatScroll) window.chatScroll.clear();
            }
            const run = beginRun(String(d.task), mode, d.os || null, d.via || '');
            runStarted(d, run);
            if (window.modeBot) window.modeBot.drop();
        };

        // Single, idempotent teardown back to the idle composer. Called from the manual
        // stop handler AND from script.js's agentComplete()/agentError() — every line is
        // safe to run twice (remove-absent-class, re-post-show are no-ops).
        function restoreIdle() {
            const sendBtnFrame = getSendFrame();
            const stopBtnFrame = getStopFrame();
            const agentStrip = document.getElementById('agentResponseStrip');

            answering = false;
            askGlowStop(false);
            askWait(false);
            chatInput.disabled = false;
            chatInput.classList.remove('agent-active');   // CSS: box unlocked + orbs crossfade back

            // Bring the grey send orb back (resumes its iconFlip); drop the stop orb's
            // pointer-events (it plays its own pop-vanish when agentComplete posts pcbtn:vanish).
            if (sendBtnFrame) sendBtnFrame.contentWindow.postMessage('sendbtn:show', '*');
            if (stopBtnFrame) stopBtnFrame.classList.remove('active');

            if (agentStrip) agentStrip.classList.remove('active');
            // A question the run was waiting on goes with it (popup/popup.tsx).
            if (window.hideUserChoice) window.hideUserChoice();

            const welcomeEl = document.getElementById('welcomeOverlay');
            if (welcomeEl) welcomeEl.classList.remove('eyes-hidden');

            // No run, no compression: a Stop retires the run before its compression
            // 'end' can reach the page, so the ring would otherwise keep breathing.
            if (window.memoryCompressionEnd) window.memoryCompressionEnd();

            adjustHeight();   // restore the ~2-line idle height
        }
        // Expose so script.js's agentComplete() can morph back on natural completion.
        window.chatInputRestoreIdle = restoreIdle;

        // Clear the previous run's visual outputs (milestones, video, reply).
        // Shared by the send path AND the New-chat button (chat.js) so a
        // fresh chat and a fresh run reset identically. Idempotent / guarded.
        function resetChatUi() {
            const milestoneStream = document.getElementById('milestoneStream');
            if (milestoneStream) milestoneStream.innerHTML = '';
            // The previous message box goes; the send path shows the new one.
            if (window.showUserMessage) window.showUserMessage('');
            // Drop the previous run's video, bot and reply, so the screen box and
            // the bottom container are live again.
            if (window.hideRunVideo) window.hideRunVideo();
            if (window.screenStageOff) window.screenStageOff();
            if (window.chainBot) window.chainBot.stop();
            if (window.hideRunReply) window.hideRunReply();
            // ...and the sub-agents' boxes under it, at once (sub_agents.js).
            if (window.subAgents) window.subAgents.clear();
            // ...and the agent's questions above it (container/ask/ask.tsx),
            // the pop-up's too: a saved question asked again (chatAskSaved)
            // goes with its chat (another chat opened).
            if (window.hideUserChoice) window.hideUserChoice();
            if (window.clearAsks) window.clearAsks();
            answering = false;
            askGlowStop(false);
            askWait(false);
            // The live turn shows no run or saved recording any more, and has
            // its screen box again.
            if (window.chatScroll) {
                window.chatScroll.setLive('', '');
                window.chatScroll.setLiveScreen(true);
            }
            // A full-size stage (Skills) gives the grid back; skills.js drops its own panel.
            const bigCenter = document.getElementById('zoneBigCenter');
            if (bigCenter) bigCenter.classList.remove('active');
            // Clear the previous run's screenshot + tool-response chain (and any
            // web/shell overlay) so a fresh chat / new run starts on a clean canvas
            // — no stale screen or "Tool response" steps bleeding into the next chat.
            if (window.clearAgentImage) window.clearAgentImage();
            if (window.toolFlow && window.toolFlow.reset) window.toolFlow.reset();
            if (window.webSearchEnd) window.webSearchEnd();
            if (window.shellEnd) window.shellEnd();
        }
        window.resetChatUi = resetChatUi;

        // The orb's click target. The orb frames take no clicks (they are 72px for
        // the glow and overhung the text box and the model picker), so this button
        // over the visible orb presses whichever orb is showing. The orb then pops
        // and posts sendbtn:clicked / pcbtn:clicked exactly as a direct click did,
        // and is skipped while its page has made it unclickable (hidden, vanishing).
        const orbHit = (root || document).querySelector('#orbHit');
        if (orbHit) {
            orbHit.addEventListener('click', () => {
                const frame = chatInput.classList.contains('agent-active') ? getStopFrame() : getSendFrame();
                const doc = frame && frame.contentDocument;
                const orb = doc && doc.getElementById('stopAgentBtn');
                if (!orb || doc.defaultView.getComputedStyle(orb).pointerEvents === 'none') return;
                orb.click();
            });
        }

        // Fast / Quality flip toggle — read by startAgent() as the run's speed mode.
        // Click spring-slides the thumb; state lives in the .quality class. The
        // floating label shows briefly after each flip (and on hover via CSS).
        const flipToggle = (root || document).querySelector('#fastQualityToggle');
        if (flipToggle) {
            let labelTimer = null;
            flipToggle.addEventListener('click', () => {
                flipToggle.classList.toggle('quality');
                flipToggle.setAttribute('aria-checked', flipToggle.classList.contains('quality') ? 'true' : 'false');
                flipToggle.classList.add('show-label');
                clearTimeout(labelTimer);
                labelTimer = setTimeout(() => flipToggle.classList.remove('show-label'), 1200);
            });
        }

        // Enter (without Shift) starts the agent; Shift+Enter inserts a newline.
        chatInput.addEventListener('keydown', (e) => {
            if (e.key === 'Enter' && !e.shiftKey) {
                e.preventDefault();
                startAgent();
            }
        });

        // Messages from the orb iframes: the grey send orb posts 'sendbtn:clicked'
        // (same as Enter), the glowing stop orb posts 'pcbtn:clicked' (it also plays
        // its own pop-vanish on click — we just morph back to idle).
        window.addEventListener('message', (e) => {
            if (e.data === 'sendbtn:clicked') {
                startAgent();
                return;
            }
            if (e.data !== 'pcbtn:clicked') return;

            // Stop the agent-text stream immediately (timer is owned by script.js).
            if (window.stopStreaming) window.stopStreaming();

            const agentText = document.getElementById('agentText');
            if (agentText) agentText.textContent = 'Stopping agent...';

            // Force-close any active tool animations immediately.
            if (window.webSearchEnd) window.webSearchEnd();
            if (window.shellEnd) window.shellEnd();
            if (window.trackingProgress) window.trackingProgress.end();   // fade the tracking-progress stream out

            // Interrupted by the user: freeze the todo and mark any still-pending
            // tasks with a ✕ (so a spinner doesn't rotate forever). Stop-only —
            // normal completion leaves the ticks alone.
            if (window.markTodoInterrupted) window.markTodoInterrupted();

            // Cap the tool-flow chain HERE, right now. The backend retires the
            // run the instant Stop is pressed, so the agent's own ending (it may
            // still be parked in an LLM call for seconds) is discarded and never
            // arrives — waiting for it would leave the chain hanging, or worse,
            // let it land on top of the next run the user starts.
            if (window.toolFlow) {
                window.toolFlow.onFlow('error', JSON.stringify({ text: 'agent interrupted' }));
                window.toolFlow.onFlow('run_end');
            }
            // The sub-agents' boxes close, all at once (sub_agents.js).
            if (window.subAgents) window.subAgents.closeAll();
            // The run's reply, like a chat: a retired run never sends its own.
            // A full-size stage (Skills) gives the grid back so it shows.
            if (window.showRunReply) window.showRunReply('Stopped.', 'stopped');
            // Coder: the terminal says so and its prompt is yours again (cli_stage.js);
            // the mode's bot kept for this run goes, and the run's bot comes in beside that "Stopped.".
            if (window.cliCoderStop) window.cliCoderStop();
            // The mode's bot kept by the left bar for this run goes now (waiting
            // for its run's Agent screen, it goes when that is up, as the run's
            // bot comes in beside the reply).
            if (window.modeBot) window.modeBot.drop();
            const bigCenter = document.getElementById('zoneBigCenter');
            if (bigCenter) bigCenter.classList.remove('active');

            fetch('/api/stop-agent', { method: 'POST' })
                .then(res => res.json())
                .then(data => {
                    console.log('Agent stop requested:', data);
                    restoreIdle();
                    chatInput.focus();
                })
                .catch(err => console.error('Error stopping agent:', err));
        });
    }

    // The box is in the page from the start (chat_input.tsx); wire it once, a
    // moment after DOMContentLoaded, when its fetched markup used to arrive.
    var mounted = false;
    function mount() {
        var wrap = document.getElementById('chatWrapper');
        var content = wrap && wrap.querySelector('.chat-container-content');
        if (!content || mounted) return;
        mounted = true;
        wireChatInput(content);
        // The parts inside it (agent_mode.js, memory_bar.js, skills.js) wire up on this.
        document.dispatchEvent(new CustomEvent('chatinput:ready'));
    }

    function schedule() { setTimeout(mount, 0); }
    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', schedule);
    } else {
        schedule();
    }
})();
