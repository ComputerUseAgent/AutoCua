// New Chat button + chat-history list — the button (chat.tsx) sits at the TOP of
// the left bar body (below the logo/cog header); this file wires it. Owns the UI for
// permanent chat memory:
//   • New chat  -> drop the active session (window.currentSessionId = null),
//     reset the screen, ready for a fresh start.
//   • History   -> GET /api/chats; click a row to reopen that session (adopts
//     its id so the next send CONTINUES it, and shows its last request,
//     reply and video like the live view after a run: window.showUserMessage /
//     window.showRunReply / window.showRunVideo).
//   • Delete    -> DELETE /api/chats/<id>.
// All persistence lives in the backend (AutoCua/agent_conversation); this file
// is pure UI. Same self-contained wire-on-'leftbar:ready' pattern as settings/settings.js.
(function () {
    'use strict';

    function escapeAttr(s) { return String(s == null ? '' : s); }

    // Fetch the session list and (re)render the history rows.
    function loadChats(list) {
        if (!list) return;
        fetch('/api/chats')
            .then(function (r) { return r.json(); })
            .then(function (rows) { renderChats(list, rows || []); })
            .catch(function () { /* non-fatal: list just stays as-is */ });
    }

    // Per-mode logos for the sidebar rows — the SAME marks the composer's
    // agent-mode picker uses (agent_mode.tsx), so a chat's row tells you at
    // a glance which agent owns it. Static path constants, no user content.
    var MODE_ICON_PATHS = {
        computer: '<rect x="3" y="4" width="18" height="12" rx="1"/><path d="M7 20h10"/><path d="M9 16v4"/><path d="M15 16v4"/>',
        mobile: '<rect x="5.5" y="2" width="13" height="20" rx="2.5"/><path d="M10.5 18h3"/>',
        coder: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 8h18"/><path d="M7 12l2.5 2.5L7 17"/><path d="M13 17h4"/>',
        browser: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18"/><ellipse cx="12" cy="12" rx="4" ry="9"/>'
    };

    function chatModeIcon(row) {
        // agent_mode is stamped at chat mint (coder-conversation work); legacy
        // rows fall back to run_pkg (ios/android -> mobile, anything else ->
        // computer, same inference the reopen path uses).
        var mode = row.agent_mode;
        if (!MODE_ICON_PATHS[mode]) {
            mode = (row.run_pkg === 'ios' || row.run_pkg === 'android') ? 'mobile'
                 : (row.run_pkg === 'browser') ? 'browser' : 'computer';
        }
        var svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
        svg.setAttribute('class', 'chat-mode-icon');
        svg.setAttribute('viewBox', '0 0 24 24');
        svg.setAttribute('fill', 'none');
        svg.setAttribute('stroke', 'currentColor');
        svg.setAttribute('stroke-width', '2');
        svg.setAttribute('stroke-linecap', 'round');
        svg.setAttribute('stroke-linejoin', 'round');
        svg.setAttribute('aria-hidden', 'true');
        svg.innerHTML = MODE_ICON_PATHS[mode];
        return svg;
    }

    // The collapsed left bar's rail (left_bar.tsx) shows a circle per chat
    // instead of the rows: same mode icon, same click, name as the tooltip.
    function railChats() {
        return document.querySelector('#leftBarRail .rail-chats');
    }

    function railDot(row, list) {
        var dot = document.createElement('button');
        dot.type = 'button';
        dot.className = 'rail-btn';
        if (row.id === window.currentSessionId) dot.classList.add('active');
        dot.dataset.id = row.id;
        dot.title = escapeAttr(row.name);
        dot.setAttribute('aria-label', row.name || 'New chat');
        dot.appendChild(chatModeIcon(row));
        dot.addEventListener('click', function () { openChat(row.id, list); });
        return dot;
    }

    function renderChats(list, rows) {
        list.innerHTML = '';
        var rail = railChats();
        if (rail) rail.innerHTML = '';
        rows.forEach(function (row) {
            var item = document.createElement('div');
            item.className = 'chat-history-item';
            if (row.id === window.currentSessionId) item.classList.add('active');
            item.dataset.id = row.id;
            item.title = escapeAttr(row.name);

            item.appendChild(chatModeIcon(row));   // which agent owns this chat

            var label = document.createElement('span');
            label.className = 'chat-history-name';
            label.textContent = row.name || 'New chat';
            item.appendChild(label);

            var more = document.createElement('button');
            more.type = 'button';
            more.className = 'chat-history-more';
            more.setAttribute('aria-label', 'Chat options');
            more.textContent = '⋯';   // ⋯ horizontal ellipsis
            more.addEventListener('click', function (e) {
                e.stopPropagation();       // open the menu, not the chat
                openItemMenu(row.id, more, list);
            });
            item.appendChild(more);

            item.addEventListener('click', function () { openChat(row.id, list); });
            list.appendChild(item);
            if (rail) rail.appendChild(railDot(row, list));
        });
    }

    // Each open is stamped: only the latest one paints its answer. A second
    // click, another row, New chat or a sent task (chat_input.js) make an
    // earlier one stale.
    var openSeq = 0;
    window.chatOpenCancel = function () { openSeq++; };

    // Reopen a saved session: adopt its id (so the next send continues it) and
    // show it like a chat (the reopen view): its earlier turns, then its last
    // request, video and reply in the live turn.
    function openChat(id, list) {
        // Another chat while a question waits here: its run is saved as waiting
        // (service.py leave_question), so this chat asks it again when opened.
        // This chat itself: it is asking already, nothing to do.
        var asking = !!(window.questionWaiting && window.questionWaiting());
        if (asking && id === window.currentSessionId) return;
        var seq = ++openSeq;
        var leave = asking;
        var left = leave ? fetch('/api/leave-question', { method: 'POST' }).catch(function () {}) : Promise.resolve();
        if (leave && window.chatInputRestoreIdle) window.chatInputRestoreIdle();
        window.currentSessionId = id;
        var rail = railChats();
        [list, rail].forEach(function (box) {
            if (!box) return;
            Array.prototype.forEach.call(box.children, function (el) {
                el.classList.toggle('active', el.dataset.id === id);
            });
        });
        // A run still going keeps its id on the live turn, so its video finds it.
        var liveEl = document.getElementById('liveTurn');
        var running = !!document.querySelector('.chat-input.agent-active');
        var liveRun = (running && liveEl && liveEl.dataset.run) || '';
        if (window.resetChatUi) window.resetChatUi();   // clear leftover live view
        if (window.chatScroll) window.chatScroll.clear();   // ...and the last chat's earlier turns
        if (window.hideWelcomeHero) window.hideWelcomeHero();   // reopening != empty state
        // Announce the reopen.
        document.dispatchEvent(new CustomEvent('chat:opened', { detail: { id: id } }));
        left.then(function () { return fetch('/api/chats/' + encodeURIComponent(id)); })
            .then(function (r) { return r.json(); })
            .then(function (data) {
                // Stale response: the user moved on (New chat, another row, the
                // same row again, a sent task) while this fetch was in flight —
                // don't repaint their new view.
                if (seq !== openSeq || window.currentSessionId !== id) return;
                if (!data || data.error) return;
                // Full life of the chat: request/outcome pairs (exchanges.json).
                var exchanges = Array.isArray(data.exchanges) ? data.exchanges : [];
                // A CODER chat renders its history in the CLI stage's own notes
                // row under the terminal.
                var isCoder = (data.agent_mode === 'coder');   // single read point of the backend marker
                if (isCoder) {
                    if (window.cliCoderHistory) window.cliCoderHistory(exchanges);
                    // Its run was left on a question (New chat, another chat, the app
                    // closed): it asks again (cli_stage.js), the answer goes on from there.
                    var lastRun = exchanges.length ? exchanges[exchanges.length - 1] : null;
                    var runAsks = (lastRun && lastRun.status === 'waiting' && Array.isArray(lastRun.asks)) ? lastRun.asks : [];
                    var runLeft = runAsks[runAsks.length - 1];
                    if (runLeft && runLeft.answer_html == null && runLeft.answer_text == null && window.cliCoderAsk) {
                        window.cliCoderAsk({ question: runLeft.question_html || '', options: runLeft.options_html || [], saved: true });
                    }
                } else {
                    // Its last turn, like the live view after a run: the request
                    // top right, the reply in the bottom container. The reply is
                    // server-rendered Markdown (markdown.py). Legacy sessions
                    // saved before exchanges existed have only the last done message.
                    var last = exchanges.length ? exchanges[exchanges.length - 1] : null;
                    // Its earlier turns above it, each with its video (chat_scroll.js),
                    // and its mode's bot beside the replies, the last one's too.
                    if (window.chatScroll) {
                        window.chatScroll.addPast(exchanges.slice(0, -1), data.agent_mode);
                        window.chatScroll.setLiveBot(data.agent_mode);
                    }
                    if (last && window.showUserMessage) window.showUserMessage(last.task || '');
                    // Its questions and their answers, as its ask box showed them
                    // (ask.tsx); a question it was left on is asked again below.
                    var asks = (last && Array.isArray(last.asks)) ? last.asks : [];
                    var lastAsk = asks[asks.length - 1];
                    // The question it was left on (asked again below): as the live
                    // pop-up asked it, with its options, or an approval's command.
                    var leftAsk = null;
                    if (last && last.status === 'waiting' && lastAsk && lastAsk.answer_html == null && lastAsk.answer_text == null) {
                        asks = asks.slice(0, -1);
                        leftAsk = lastAsk;
                    }
                    if (window.askRestore) window.askRestore(asks);
                    var reply = last ? (last.done_html || '') : (data.last_done_message_html || '');
                    if (last && last.status === 'waiting') {
                        // Its run was left on a question (New chat, another chat,
                        // the app closed): it asks again, the answer goes on from there.
                        if (window.chatAskSaved) window.chatAskSaved(last.answer_html || reply, data.agent_mode === 'browser' ? 'browser' : '', leftAsk);
                    // still: no glide to its end, the view opens on the last turn (below).
                    } else if (reply && window.showRunReply) window.showRunReply(reply, (last && last.status) || 'success', true);
                    // And its video, where it was when the run ended: a Computer
                    // use run's on its stage (run_bot.js). The backend sends
                    // video_url only while that run's video is on disk. Browser and
                    // iOS keep no screen once a run is over (not even an older
                    // Browser recording).
                    var noVideo = data.agent_mode === 'browser' || data.agent_mode === 'mobile';
                    var video = (last && !noVideo && last.video_url) || '';
                    if (window.chatScroll) {
                        window.chatScroll.setLive(liveRun, (last && last.recording) || '');
                        // Nothing for its screen (Browser, iOS, or its video is gone):
                        // no empty box, like its earlier turns.
                        window.chatScroll.setLiveScreen(running || !!video);
                    }
                    if (video && window.showRunVideo) {
                        if (data.agent_mode === 'computer' && window.screenStageOn) window.screenStageOn();
                        window.showRunVideo(video, id);
                    }
                    // It opens on its last turn, the earlier ones a scroll up.
                    if (window.chatScroll) window.chatScroll.toLive(null, true);
                }
                // Restore the memory bar to this chat's last context size + cap and
                // show it (the bar hides only for a brand-new chat).
                if (window.updateMemoryBar) window.updateMemoryBar(data.context_tokens || 0, data.context_cap || 300000);
                if (window.showMemoryBar) window.showMemoryBar();
                // Per-chat mode lock: the chat follows the agent that ran it.
                // coder marker -> Coder (the terminal re-pins via the silent
                // set below); ios/android -> Mobile use with the device tick
                // CLEARED (the phone session is gone — the user re-picks
                // iOS/Android to re-pair); any desktop pkg -> Computer use;
                // untagged -> free.
                var pkg = data.run_pkg || '';
                var lockMode = isCoder ? 'coder'
                    : ((pkg === 'ios' || pkg === 'android') ? 'mobile'
                    : (pkg === 'browser' ? 'browser'
                    : (pkg ? 'computer' : null)));
                document.dispatchEvent(new CustomEvent('agentmode:lock', { detail: { mode: lockMode } }));
                if (lockMode) {
                    document.dispatchEvent(new CustomEvent('agentmode:set', {
                        detail: lockMode === 'mobile' ? { mode: 'mobile', sub: null } : { mode: lockMode }
                    }));
                } else if (document.body.classList.contains('cli-coder')) {
                    // Untagged chat opened while the Coder terminal is pinned —
                    // its notes render in the stage BEHIND the panel and would be
                    // invisible. Hand the view back to the default mode (the CLI
                    // stage follows the silent set and slides the terminal away).
                    document.dispatchEvent(new CustomEvent('agentmode:set', { detail: { mode: 'computer' } }));
                }
            })
            .catch(function () { /* non-fatal */ });
    }

    function deleteChat(id, list) {
        fetch('/api/chats/' + encodeURIComponent(id), { method: 'DELETE' })
            .then(function (r) { return r.json(); })
            .then(function () {
                // If we deleted the open chat, fall back to the SAME fresh-start
                // state as the New-chat button — resetChatUi alone left the memory
                // bar filled, the hero hidden, and the mode picker locked to a
                // chat that no longer exists.
                if (window.currentSessionId === id) {
                    startNewChat();
                }
                loadChats(list);
            })
            .catch(function () { /* non-fatal */ });
    }

    // Download a session's saved conversation (the agent's exact optimized
    // memory) to the user's Downloads folder — a debug aid to inspect what's
    // actually stored. The backend writes the file; we toast the saved path.
    function downloadChat(id) {
        fetch('/api/chats/' + encodeURIComponent(id) + '/download', { method: 'POST' })
            .then(function (r) { return r.json(); })
            .then(function (data) {
                if (data && data.path) {
                    if (window.showToast) window.showToast('Saved in Downloads');
                } else if (window.showToast) {
                    window.showToast((data && data.error) || 'Nothing saved for this chat yet');
                }
            })
            .catch(function () { if (window.showToast) window.showToast('Download failed'); });
    }

    // Per-chat "⋯" menu (Download / Delete). Appended to <body> and fixed-
    // positioned next to the kebab so the left bar's overflow can't clip it.
    var openMenuEl = null;
    function closeItemMenu() {
        if (!openMenuEl) return;
        openMenuEl.remove();
        openMenuEl = null;
        document.removeEventListener('click', closeItemMenu, true);
        document.removeEventListener('keydown', onMenuKey, true);
    }
    function onMenuKey(e) { if (e.key === 'Escape') closeItemMenu(); }
    function openItemMenu(id, anchor, list) {
        closeItemMenu();
        var menu = document.createElement('div');
        menu.className = 'chat-item-menu';

        var dl = document.createElement('button');
        dl.type = 'button';
        dl.className = 'chat-item-menu-action';
        dl.textContent = 'Download conversation';
        dl.addEventListener('click', function (e) {
            e.stopPropagation(); closeItemMenu(); downloadChat(id);
        });

        var del = document.createElement('button');
        del.type = 'button';
        del.className = 'chat-item-menu-action danger';
        del.textContent = 'Delete';
        del.addEventListener('click', function (e) {
            e.stopPropagation(); closeItemMenu(); deleteChat(id, list);
        });

        menu.appendChild(dl);
        menu.appendChild(del);
        document.body.appendChild(menu);

        var r = anchor.getBoundingClientRect();
        var w = menu.offsetWidth || 190;
        menu.style.top = (r.bottom + 4) + 'px';
        menu.style.left = Math.max(8, Math.min(r.left, window.innerWidth - w - 8)) + 'px';

        openMenuEl = menu;
        // Defer so the click that opened the menu doesn't immediately close it.
        setTimeout(function () {
            document.addEventListener('click', closeItemMenu, true);
            document.addEventListener('keydown', onMenuKey, true);
        }, 0);
    }

    function startNewChat() {
        // Tell the backend the live view is abandoned: stops any running agent
        // and invalidates its run id so late pushes (todo/milestone watchers,
        // run-end Agent Notes) can't repaint the freshly reset UI below.
        fetch('/api/new-chat', { method: 'POST' }).catch(function () { /* non-fatal */ });
        window.currentSessionId = null;          // fresh start: no memory loaded
        // A fresh chat has no mode history — unlock the mode picker.
        document.dispatchEvent(new CustomEvent('agentmode:lock', { detail: { mode: null } }));
        // ...and start it on the DEFAULT mode: a new chat is Computer use, This
        // PC, until the user picks otherwise (from Daisy chain too: its phones
        // go, daisy_session.js). Silent set (no agentmode:changed), so no
        // side effects fire (e.g. ios_session pairing); the CLI stage follows
        // via its own agentmode:set listener and slides the terminal away.
        document.dispatchEvent(new CustomEvent('agentmode:set', { detail: { mode: 'computer', sub: 'thispc' } }));
        // Roll a run-active composer back to idle (orbs/strip/box) — idempotent,
        // and agentComplete won't do it for us now that its push is invalidated.
        if (window.chatInputRestoreIdle) window.chatInputRestoreIdle();
        // Same reason for the tracking-progress stream: its fade normally comes from
        // agentComplete; clear it here so a mid-run New chat can't leave old text.
        if (window.trackingProgress) window.trackingProgress.start();
        if (window.resetChatUi) window.resetChatUi();
        if (window.chatScroll) window.chatScroll.clear();       // no earlier turns
        openSeq++;                                              // and no late reopen
        if (window.resetMemoryBar) window.resetMemoryBar();     // empty the memory bar
        if (window.hideMemoryBar) window.hideMemoryBar();       // hide it (only new chat hides)
        if (window.showWelcomeHero) window.showWelcomeHero();   // bring back the hero
        var input = document.querySelector('.chat-input');
        if (input) { input.disabled = false; input.focus(); }
        // Announce the fresh start.
        document.dispatchEvent(new CustomEvent('chat:new'));
        document.dispatchEvent(new CustomEvent('chats:refresh'));   // clears highlight
    }

    // The New chat button is in the bar from the start (chat.tsx, at the top
    // of the body); this wires it, once, and builds the rest under it.
    var mounted = false;
    function mount(bar) {
        if (!bar || mounted) return;
        var body = bar.querySelector('.left-bar-body');
        var btn = body && body.querySelector('.new-chat-btn');
        if (!btn) return;
        mounted = true;
        btn.addEventListener('click', startNewChat);

        // History list lives directly under the New-chat button.
        var list = body.querySelector('.chat-history-list');
        if (!list) {
            list = document.createElement('div');
            list.className = 'chat-history-list';
            body.insertBefore(list, btn.nextSibling);
        }

        // The collapsed bar's rail: New chat as a circle, then the
        // chats' circles (filled by renderChats).
        var rail = bar.querySelector('#leftBarRail');
        if (rail && !rail.querySelector('.rail-chats')) {
            var dot = document.createElement('button');
            dot.type = 'button';
            dot.className = 'rail-btn';
            dot.title = 'New chat';
            dot.setAttribute('aria-label', 'New chat');
            dot.appendChild(btn.querySelector('.new-chat-icon').cloneNode(true));
            dot.addEventListener('click', startNewChat);
            var chats = document.createElement('div');
            chats.className = 'rail-chats';
            rail.appendChild(dot);
            rail.appendChild(chats);
        }
        loadChats(list);
        reopenAtStart(list);
    }

    // The app's start checks its last chat (the newest, /api/chats) as a chat
    // opened checks its last run (openChat): when that run still waits on a
    // question (the app was quit, or New chat clicked, with it unanswered),
    // the chat opens once the intro is gone, asking it again (chatAskSaved),
    // unless a chat was opened or a task sent meanwhile.
    var startChecked = false;
    function reopenAtStart(list) {
        if (startChecked) return;
        startChecked = true;
        fetch('/api/chats')
            .then(function (r) { return r.json(); })
            .then(function (rows) {
                var id = Array.isArray(rows) && rows[0] && rows[0].id;
                if (!id) return null;
                return fetch('/api/chats/' + encodeURIComponent(id))
                    .then(function (r) { return r.json(); })
                    .then(function (data) {
                        var ex = (data && Array.isArray(data.exchanges)) ? data.exchanges : [];
                        if (!ex.length || ex[ex.length - 1].status !== 'waiting') return;
                        var tries = 0;
                        (function whenSplashGone() {
                            if (document.getElementById('splashOverlay') && tries++ < 100) return setTimeout(whenSplashGone, 200);
                            if (window.currentSessionId || document.querySelector('.chat-input.agent-active')) return;
                            openChat(id, list);
                        })();
                    });
            })
            .catch(function () { /* non-fatal: the app starts on a new chat */ });
    }

    // Reload the list whenever a run ends or a new chat is started.
    document.addEventListener('chats:refresh', function () {
        var list = document.querySelector('.chat-history-list');
        if (list) loadChats(list);
    });

    // Wire when left_bar.js says the bar is ready.
    document.addEventListener('leftbar:ready', function (e) {
        mount((e && e.detail && e.detail.bar) || document.getElementById('leftBar'));
    });
})();
