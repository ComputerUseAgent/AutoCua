// =====================================================================
// The chat's scroll (chat_scroll.css). #chatScroll holds the chat's earlier
// turns (#chatPast) and then the live one (#liveTurn, whose zones the
// user, screen and agent containers' components fill and drive).
//   • Earlier turns are built here: from the live turn when the next task
//     is sent (archiveLive, chat_input.js) and from a reopened chat's saved
//     exchanges (addPast, chat/chat.js). Same classes as the live zones, so
//     they look the same; no ids, so the live hooks never reach them.
//   • Scrolling: a sent task's turn comes in below the last reply and the
//     chat glides up to it; a reopened chat opens on its last turn (toLive).
//     A run's reply glides the chat down to its last line (toEnd,
//     run_reply.js). The top and bottom edges fade while there is more chat
//     that way.
//   • A run's video can come after its turn became an earlier one (the next
//     task was sent while it was being compressed): videoTurn finds its turn
//     by run id or recording folder, showVideo puts it there (screen.js).
//   • Each turn knows its mode's bot (data-bot: 'computer', 'browser', 'mobile'),
//     the one beside its reply (run_reply.css).
//   • A sub-agent's box opening or closing under the live turn's tools
//     (sub_agents.js): a view at the chat's end goes along with it (follow).
//   • The agent asks (container/ask): the chat goes down with the question,
//     so the live turn's tools and bot stay in view above the box the user
//     answers in (keepAsk).
//   • The Agent screen open big (live_view.js): all of it stays in view, its
//     box's end on the frame's bottom, whatever is written above it (toLive,
//     keepAsk).
//   window.chatScroll = { archiveLive, addPast, clear, toLive, toEnd, follow, keepEnd,
//                         setLive, setLiveScreen, setLiveShape, setLiveBot, videoTurn, showVideo }
// =====================================================================
(function () {
    'use strict';

    var BG = '/simulation_background.mp4';      // the screen stage's background (run_bot.js)

    function byId(id) { return document.getElementById(id); }
    function div(cls) {
        var d = document.createElement('div');
        d.className = cls;
        return d;
    }
    // The recording folder in a run video's url (/api/recordings/<folder>/<file>),
    // the same name a saved exchange keeps as `recording`.
    function recOf(url) {
        var m = /\/api\/recordings\/([^/]+)\//.exec(url || '');
        return m ? m[1] : '';
    }
    function reduced() {
        return !!(window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches);
    }

    // Where the chat stands when the live turn's top is one gap inside the
    // frame's top line (its message there).
    function liveTop(sc, live) {
        return live.offsetTop - (parseFloat(getComputedStyle(sc).paddingTop) || 0);
    }

    // ── The edge fades: on while the chat goes on past that edge ──────────
    // Also notes whether the view is at the chat's end or on the live turn,
    // so a window resize can keep it there (the turns' screens resize with
    // the frame).
    var fadeQueued = false, atLive = false, atEnd = false;
    function fades() {
        fadeQueued = false;
        var sc = byId('chatScroll'), live = byId('liveTurn');
        if (!sc) return;
        var rest = sc.scrollHeight - sc.clientHeight - sc.scrollTop;
        sc.classList.toggle('fade-top', sc.scrollTop > 1);
        sc.classList.toggle('fade-bottom', rest > 1);
        atEnd = rest <= 2;
        if (live) atLive = Math.abs(sc.scrollTop - Math.min(liveTop(sc, live), sc.scrollHeight - sc.clientHeight)) <= 2;
    }
    function queueFades() {
        if (fadeQueued) return;
        fadeQueued = true;
        requestAnimationFrame(fades);
    }

    // ── Each turn's message box height ───────────────────────────────────
    // On the turn as --turn-msg-h. It sized the screen while the screen had a
    // row of its own; since the screen sits in the tool box (2026-10-17,
    // chat_scroll.css) nothing reads it.
    var msgRO = null;
    function fitMsg(box) {
        var turn = box.parentElement;
        if (!turn || !turn.classList.contains('chat-turn')) return;
        if (box.classList.contains('is-empty')) turn.style.removeProperty('--turn-msg-h');
        else turn.style.setProperty('--turn-msg-h', box.offsetHeight + 'px');
    }
    function watchMsg(box) {
        if (!box) return;
        fitMsg(box);
        if (!('ResizeObserver' in window)) return;
        if (!msgRO) {
            msgRO = new ResizeObserver(function (entries) {
                entries.forEach(function (e) { fitMsg(e.target); });
            });
        }
        msgRO.observe(box);
    }

    // ── Media of earlier turns: loaded only near the view ─────────────────
    var io = null;
    function wake(zone, near) {
        zone.dataset.near = near ? '1' : '';
        var video = zone.querySelector('.run-video');
        if (near && video && video.dataset.src && video.getAttribute('src') !== video.dataset.src) {
            video.src = video.dataset.src;
        }
        var bg = zone.querySelector('.cu-bg');
        if (!bg) return;
        // An earlier turn's background is loaded near the view and stays on
        // its first frame: it is not played. The page draws one moving
        // background smoothly, the live turn's (run_bot.js). With an earlier
        // turn's playing beside it the whole page fell from 60 frames a second
        // to 15, and pausing the earlier one alone brought 60 back (measured in
        // the app's own window on 2026-11-28, with its page idle meanwhile).
        if (near && !bg.getAttribute('src')) {
            bg.preload = 'auto';            // the first frame shows without play()
            bg.src = BG;
        }
    }
    function watch(zone) {
        if (!('IntersectionObserver' in window)) return wake(zone, true);
        if (!io) {
            io = new IntersectionObserver(function (entries) {
                entries.forEach(function (e) { wake(e.target, e.isIntersecting); });
            }, { root: byId('chatScroll'), rootMargin: '50% 0px' });
        }
        io.observe(zone);
    }
    function release(root) {
        if (msgRO) root.querySelectorAll('.user-container').forEach(function (b) { msgRO.unobserve(b); });
        root.querySelectorAll('video').forEach(function (v) {
            v.onloadedmetadata = v.onloadeddata = v.onseeked = v.onerror = null;
            v.pause();
            v.removeAttribute('src');
            v.load();                       // lets go of the file and the decoder
        });
    }

    // ── Building an earlier turn ──────────────────────────────────────────
    // The screen box of a turn, made on first need (a late video can come to
    // a turn that had nothing to show).
    function screenZone(turn) {
        var zone = turn.querySelector('.screen-container');
        if (zone) return zone;
        zone = div('container-zone screen-container' + (turn.dataset.stage ? ' cu-stage' : ''));
        if (turn.dataset.stage) {
            var bg = document.createElement('video');
            bg.className = 'cu-bg';
            bg.muted = true;
            bg.loop = true;
            bg.playsInline = true;
            bg.preload = 'none';
            bg.setAttribute('aria-hidden', 'true');
            zone.appendChild(bg);
        }
        zone.appendChild(div('screenshot-frame'));
        turn.insertBefore(zone, turn.querySelector('.agent-container'));
        turn.classList.remove('no-screen');
        watch(zone);
        return zone;
    }

    // Its run's video in a turn's screen box. Until it plays it shows the run's
    // last screen: the cover picture (the last screenshot, or the frame the
    // live player showed), or with none its own last frame. A video that
    // cannot play leaves the last screenshot up.
    function showVideo(turn, url, cover) {
        var zone = screenZone(turn);
        var frame = zone.querySelector('.screenshot-frame');
        var img = frame.querySelector('.stream-image');
        var video = frame.querySelector('.run-video');
        if (!video) {
            video = document.createElement('video');
            video.className = 'run-video';
            video.controls = true;
            video.playsInline = true;
            video.preload = 'metadata';
            frame.appendChild(video);
        }
        cover = cover || (img && img.getAttribute('src')) || '';
        if (cover) video.poster = cover;
        else video.removeAttribute('poster');
        function swapIn() {
            video.onloadeddata = video.onseeked = null;
            if (video.videoHeight) {   // on its turn (chat_scroll.css)
                turn.style.setProperty('--screen-ar', String(video.videoWidth / video.videoHeight));
            }
            video.style.display = '';
            if (img) img.style.display = 'none';
        }
        video.style.display = cover ? '' : 'none';
        if (cover && img) img.style.display = 'none';
        video.onloadedmetadata = cover ? null : function () {
            video.onloadedmetadata = null;
            if (isFinite(video.duration) && video.duration > 0) video.currentTime = video.duration;
        };
        video.onloadeddata = function () { if (!video.seeking) swapIn(); };
        video.onseeked = swapIn;
        video.onerror = function () {
            video.onloadedmetadata = video.onloadeddata = video.onseeked = video.onerror = null;
            delete video.dataset.src;          // not fetched again near the view; a late video sets it
            video.removeAttribute('src');
            video.style.display = 'none';
            if (img) img.style.display = '';
        };
        video.dataset.src = url;
        if (zone.dataset.near) video.src = url;     // else when it comes near the view
        if (!turn.dataset.rec) turn.dataset.rec = recOf(url);
    }

    // t = { text, stage, ar, image, video, cover, reply (html), ended, run, rec, msgH, bot, asks (html) }
    function buildTurn(t) {
        var turn = div('chat-turn');
        if (t.stage) turn.dataset.stage = '1';
        if (t.bot) turn.dataset.bot = t.bot;
        if (t.run) turn.dataset.run = t.run;
        if (t.rec) turn.dataset.rec = t.rec;
        if (t.msgH) turn.style.setProperty('--turn-msg-h', t.msgH);   // until it is measured in place

        var msg = div('container-zone user-container');
        if (t.via) {                      // where it came from ("sent via: Telegram"), as the live box shows it
            var via = div('user-message-via');
            via.textContent = t.via;
            msg.appendChild(via);
        }
        var text = div('user-message-text');
        text.textContent = t.text || '';
        msg.appendChild(text);
        turn.appendChild(msg);

        if (t.asks) {                     // the agent's questions and their answers (container/ask)
            var asks = div('container-zone ask-container');
            asks.innerHTML = String(t.asks);
            turn.appendChild(asks);
        }

        if (t.reply != null) {
            var bottom = div('container-zone agent-container show-reply');
            var reply = div('bl-panel reply-panel md' + (t.ended ? ' is-ended' : ''));
            reply.innerHTML = String(t.reply);
            bottom.appendChild(reply);
            turn.appendChild(bottom);
        }

        if (t.image || t.video) {
            var zone = screenZone(turn);
            if (t.ar) turn.style.setProperty('--screen-ar', t.ar);
            if (t.image) {
                var img = document.createElement('img');
                img.className = 'stream-image';
                img.alt = 'Agent screen';
                img.src = t.image;
                zone.querySelector('.screenshot-frame').appendChild(img);
            }
            if (t.video) showVideo(turn, t.video, t.cover);
        } else {
            turn.classList.add('no-screen');
        }
        return turn;
    }
    // In the chat: its message box measured for its screen from now on, with
    // the chevron that opens a long message (user.js).
    function place(turn) {
        byId('chatPast').appendChild(turn);
        watchMsg(turn.querySelector('.user-container'));
        if (window.userExpand) window.userExpand.attach(turn.querySelector('.user-container'));
    }

    // The frame the live player shows, as a picture, so its copy shows it at
    // once instead of loading black.
    function frameOf(video) {
        try {
            if (!video || video.readyState < 2 || !video.videoWidth) return '';
            var c = document.createElement('canvas');
            c.width = video.videoWidth;
            c.height = video.videoHeight;
            c.getContext('2d').drawImage(video, 0, 0);
            return c.toDataURL('image/jpeg', 0.85);
        } catch (e) {
            return '';
        }
    }

    // The next task was sent: the live turn becomes an earlier one, as it is
    // now (message, video or last screenshot, reply), before its zones are
    // cleared for the new task. Nothing to keep (no task on screen yet, or a
    // send that never started): null. Returns where it was, for toLive.
    function archiveLive() {
        var live = byId('liveTurn'), past = byId('chatPast');
        var msgZone = byId('userContainer'), msg = byId('userMessageText');
        if (!live || !past || !msg || !msgZone || msgZone.classList.contains('is-empty')) return null;
        var screen = byId('screenContainer'), bottom = byId('agentContainer');
        var replyEl = (bottom && bottom.classList.contains('show-reply')) ? bottom.querySelector('.reply-panel') : null;
        var video = screen && screen.querySelector('.run-video');
        var img = screen && screen.querySelector('.stream-image');
        var vsrc = (video && video.getAttribute('src')) || '';
        var isrc = (img && img.getAttribute('src')) || '';
        // A turn left on a question (chat.js) has only that to keep.
        var askEl = byId('askContainer');
        var asks = (askEl && !askEl.classList.contains('is-empty')) ? askEl.innerHTML : '';
        if (!replyEl && !vsrc && !isrc && !asks) return null;
        var top = live.getBoundingClientRect().top;
        var noScreen = live.classList.contains('no-screen');
        var viaEl = byId('userMessageVia');
        var turn = buildTurn({
            text: msg.textContent,
            via: (viaEl && !viaEl.hidden) ? viaEl.textContent : '',
            stage: !!(screen && screen.classList.contains('cu-stage')),
            ar: live.style.getPropertyValue('--screen-ar'),
            image: noScreen ? '' : isrc,
            video: noScreen ? '' : vsrc,
            cover: vsrc ? (video.getAttribute('poster') || frameOf(video)) : '',
            reply: replyEl ? replyEl.innerHTML : null,
            ended: !!(replyEl && replyEl.classList.contains('is-ended')),
            run: live.dataset.run || '',
            rec: live.dataset.rec || recOf(vsrc),
            msgH: live.style.getPropertyValue('--turn-msg-h'),
            bot: live.dataset.bot || '',
            asks: asks
        });
        place(turn);
        return { turn: turn, top: top };
    }

    // A chat's mode -> the bot beside its replies (run_reply.css): its own
    // (only iOS chats are saved as 'mobile'), or none (AutoCua's, a chat from
    // before modes were saved).
    function botOf(mode) {
        return (mode === 'computer' || mode === 'browser' || mode === 'mobile') ? mode : '';
    }

    // A turn's questions and their answers (its row's `asks`, service.py),
    // in the ask box's own markup (container/ask/ask.tsx).
    function asksHtml(list) {
        if (!Array.isArray(list) || !list.length) return '';
        return '<div class="ask-box">' + list.map(function (a) {
            var answer = '';
            if (a && a.answer_html != null) {
                answer = '<div class="ask-answer md">' + a.answer_html + '</div>';
            } else if (a && a.answer_text != null) {
                var t = document.createElement('div');
                t.className = 'ask-answer';
                t.textContent = String(a.answer_text);
                answer = t.outerHTML;
            }
            return '<div class="ask-item"><div class="ask-question md">' + ((a && a.question_html) || '') +
                '</div>' + answer + '</div>';
        }).join('') + '</div>';
    }

    // A reopened chat's turns before its last one (its exchanges rows). A
    // Computer use chat's videos on the stage's background; Browser and iOS
    // turns keep no screen (not even an older Browser recording).
    function addPast(rows, mode) {
        var past = byId('chatPast');
        if (!past) return;
        (rows || []).forEach(function (x) {
            if (!x) return;
            var asks = asksHtml(x.asks);
            // A run left on a question: that question is its last word, in
            // its ask box (or as its reply, from before asks were saved).
            var waiting = x.status === 'waiting';
            place(buildTurn({
                text: x.task || '',
                stage: mode === 'computer',
                bot: botOf(mode),
                video: (mode === 'browser' || mode === 'mobile') ? '' : (x.video_url || ''),
                reply: (waiting && asks) ? null : ((waiting ? x.answer_html : x.done_html) || ''),
                ended: (x.status || 'success') !== 'success' && !waiting,
                rec: x.recording || recOf(x.video_url),
                asks: asks
            }));
        });
        queueFades();
    }

    // New chat, or another chat opened: no earlier turns.
    function clear() {
        var past = byId('chatPast');
        if (io) {
            io.disconnect();
            io = null;
        }
        if (past) {
            release(past);
            past.innerHTML = '';
        }
        var sc = byId('chatScroll');
        if (sc) sc.scrollTop = 0;
        queueFades();
    }

    // Which run (run id, from the backend's 'started') or saved recording the
    // live turn shows; a late video finds its turn by them.
    function setLive(run, rec) {
        var live = byId('liveTurn');
        if (!live) return;
        if (run) live.dataset.run = run;
        else delete live.dataset.run;
        if (rec) live.dataset.rec = rec;
        else delete live.dataset.rec;
    }

    // The live turn without its screen box (a reopened turn with nothing to
    // show), or with it again (a new run, a screenshot, its video).
    function setLiveScreen(on) {
        var live = byId('liveTurn');
        if (live) live.classList.toggle('no-screen', !on);
    }

    // The live turn's screen shape before its first screenshot (chat_input.js:
    // a Computer use run's, this screen's), at once, not eased: so nothing
    // moves when the first one comes (owner, 2026-10-18).
    function setLiveShape(ar) {
        var live = byId('liveTurn');
        if (!live || !(ar > 0)) return;
        live.style.transition = 'none';
        live.style.setProperty('--screen-ar', String(ar));
        void live.offsetWidth;
        live.style.transition = '';
    }

    // The bot beside the live turn's reply: a sent task's (chat_input.js:
    // 'computer', 'browser', 'mobile' for iOS) or a reopened chat's (chat.js, its
    // saved mode).
    function setLiveBot(bot) {
        var live = byId('liveTurn');
        if (!live) return;
        bot = botOf(bot);
        if (bot) live.dataset.bot = bot;
        else delete live.dataset.bot;
    }

    // The turn a run's video belongs to: the one with that run id, else the
    // one with that recording (a reopened chat's turns know only that). A
    // call with no run id (not a backend push) for a live turn that knows
    // neither: the live turn. null: no turn of this chat view (a pushed run
    // that saved no turn here yet).
    function videoTurn(runId, url) {
        var live = byId('liveTurn');
        var turns = [].slice.call(document.querySelectorAll('#chatPast > .chat-turn'));
        if (live) turns.push(live);
        function find(key, value) {
            if (!value) return null;
            for (var i = turns.length - 1; i >= 0; i--) {
                if (turns[i].dataset[key] === value) return turns[i];
            }
            return null;
        }
        var turn = find('run', runId) || find('rec', recOf(url));
        if (turn || runId || !live || live.dataset.run || live.dataset.rec) return turn;
        return live;
    }

    // The line the chat ends on: the frame's bottom, or the top of the box the
    // user answers in while that is up over the chat's bottom (keepAsk).
    function endLine(sc) {
        var strip = byId('agentResponseStrip'), bottom = sc.getBoundingClientRect().bottom;
        return (strip && strip.querySelector('.popup')) ? Math.min(bottom, strip.getBoundingClientRect().top) : bottom;
    }
    // The Agent screen open big (live_view.js): the live turn's bottom
    // container, which then holds that screen alone. null while it is not.
    function bigBox(live) {
        return live.classList.contains('agent-screen-open') ? byId('agentContainer') : null;
    }
    // How far the chat has to go down for `box` to end one gap inside `line`.
    function toBoxEnd(sc, box, line) {
        return box.getBoundingClientRect().bottom - (line - (parseFloat(getComputedStyle(sc).paddingTop) || 0));
    }

    // Bring the live turn into view: toward its top one gap inside the
    // frame's top line, as far as the chat goes (the live turn is only as
    // tall as it is, so with room below it nothing moves). After archiveLive,
    // the new earlier turn first takes the old live turn's place on screen.
    // With the Agent screen open big, all of that screen: its box is as tall
    // as the frame leaves under the message, so with the agent's questions
    // written above it (container/ask) the turn is taller than the frame, and
    // the chat stands on the box's end, not on the turn's top (owner,
    // 2026-12-16: the screen went down out of the frame with each question).
    var GLIDE_MS = 1000;        // a glide is over by then
    var glideTo = -1, glideUntil = 0;
    function toLive(prev, instant) {
        var sc = byId('chatScroll'), live = byId('liveTurn');
        if (!sc || !live) return;
        stopFollow();
        if (prev && prev.turn && prev.turn.isConnected) {
            sc.scrollTop += prev.turn.getBoundingClientRect().top - prev.top;
        }
        var target = liveTop(sc, live), big = bigBox(live);
        if (big) target = Math.max(target, sc.scrollTop + toBoxEnd(sc, big, endLine(sc)));
        if (instant || reduced()) sc.scrollTop = target;
        else {
            sc.scrollTo({ top: target, behavior: 'smooth' });
            glideTo = target;                   // keepAsk leaves the chat to this glide
            glideUntil = performance.now() + GLIDE_MS;
        }
        atLive = true;
        queueFades();
    }

    // Down to the chat's last line, the live turn's end: a run's reply came
    // in (run_reply.js), the chat glides down to where it ends.
    function toEnd(instant) {
        var sc = byId('chatScroll');
        if (!sc) return;
        stopFollow();
        var target = sc.scrollHeight - sc.clientHeight;
        if (instant || reduced()) sc.scrollTop = target;
        else sc.scrollTo({ top: target, behavior: 'smooth' });
        queueFades();
    }

    // A sub-agent's box opens or closes under the live turn's tools
    // (sub_agents.js, 0.35 s): if the view is at the chat's end, it goes
    // along with the box frame by frame, so the chat glides with it. Never
    // past the live turn's top (its message stays in view) and never up. A
    // view the user scrolled up, or scrolls while it follows, stays.
    // toLive and toEnd take over from it.
    var FOLLOW_MS = 450;
    var followRaf = 0, followUntil = 0, followAt = 0;
    function followStep(now) {
        followRaf = 0;
        var sc = byId('chatScroll'), live = byId('liveTurn');
        if (!sc || !live) return;
        var max = sc.scrollHeight - sc.clientHeight;
        if (sc.scrollTop < Math.min(followAt, max) - 1) return;     // the user scrolled up
        var target = Math.min(max, liveTop(sc, live));
        if (target > sc.scrollTop) sc.scrollTop = target;
        followAt = sc.scrollTop;
        if (now < followUntil) followRaf = requestAnimationFrame(followStep);
    }
    function follow() {
        var sc = byId('chatScroll');
        if (!sc) return;
        if (!followRaf) {
            if (sc.scrollHeight - sc.clientHeight - sc.scrollTop > 2) return;   // not at its end
            followAt = sc.scrollTop;
            followRaf = requestAnimationFrame(followStep);
        }
        followUntil = performance.now() + FOLLOW_MS;
    }
    function stopFollow() {
        if (followRaf) cancelAnimationFrame(followRaf);
        followRaf = 0;
    }

    // The agent asked: the box the user answers in opens over the chat's
    // bottom with the question in it (popup.tsx), and once answered the
    // question and its answer come in above the live turn's tools
    // (container/ask/ask.tsx), pushing them and the run's bot down, both
    // 0.34 s. On every frame they move (a ResizeObserver on both, wire), the
    // chat gets room under its end as tall as that box covers it, and goes
    // down as far as it takes for the tools to stay in view above the box:
    // never so far that the top of the questions asked before (none yet: of
    // the tools) goes out at the top, and never up.
    // The box closing gives the room back. ask_user is answered in the chat
    // box instead, and the live turn waits as a bubble beside the bot
    // (.ask-wait, chat_input.js): the chat goes down until that bubble is in
    // view, always (owner), even when a long question's top goes out. Once the
    // answer is sent (keepEnd), the screen and the chain come back and the
    // answer slides in under the question: for that long the chat keeps going
    // down with them, so they stay in view too.
    // With the Agent screen open big (live_view.js) that screen stays in view,
    // all of it, whatever is written above it: a question and its answer
    // coming in above it push it down, and the chat goes down as far, so its
    // box ends on the frame's bottom (above the box the user answers in while
    // that is up), also when the questions' top goes out at the top for it.
    var askRoom = 0, askEndUntil = 0;
    function keepAsk() {
        var sc = byId('chatScroll'), live = byId('liveTurn'), ask = byId('askContainer');
        var strip = byId('agentResponseStrip');
        if (!sc || !live || !ask || !strip) return;
        var asking = !!strip.querySelector('.popup');
        var waiting = live.classList.contains('ask-wait') || performance.now() < askEndUntil;
        var big = bigBox(live);
        var frame = sc.getBoundingClientRect();
        var line = asking ? Math.min(frame.bottom, strip.getBoundingClientRect().top) : frame.bottom;
        var room = Math.max(0, Math.round(frame.bottom - line));
        if (room !== askRoom) {
            askRoom = room;
            sc.style.paddingBottom = room ? 'calc(var(--main-pad) + ' + room + 'px)' : '';
        }
        if (!(asking || waiting || big)) return;
        var by = 0;
        var top = ask.classList.contains('is-empty') ? byId('agentContainer') : ask;
        if (top && (asking || waiting)) {
            var pad = parseFloat(getComputedStyle(sc).paddingTop) || 0;
            var down = live.getBoundingClientRect().bottom - (line - pad);
            by = waiting ? down : Math.min(down, top.getBoundingClientRect().top - (frame.top + pad));
        }
        if (big) {
            var end = toBoxEnd(sc, big, line);
            // Opened big just now: toLive's glide is on its way to that very place.
            var gliding = performance.now() < glideUntil && Math.abs(sc.scrollTop + end - glideTo) <= 2;
            if (!gliding) by = Math.max(by, end);
        }
        if (by > 0.5) sc.scrollTop += by;
    }

    function keepEnd(ms) {
        askEndUntil = performance.now() + (ms || 0);
        keepAsk();
    }

    function wire() {
        var sc = byId('chatScroll');
        if (!sc) return;
        sc.addEventListener('scroll', queueFades, { passive: true });
        if ('ResizeObserver' in window) {
            var ro = new ResizeObserver(queueFades);
            ro.observe(sc);
            ['chatPast', 'liveTurn'].forEach(function (id) { if (byId(id)) ro.observe(byId(id)); });
        }
        // A window resize: the turns' screens resize with the frame, so the view
        // stays at the chat's end, or on the live turn, if it was there. Their
        // message boxes are measured first (their text size follows the
        // window), so it lands where they leave it.
        if ('ResizeObserver' in window) {
            var size = '';
            new ResizeObserver(function () {
                var now = sc.clientWidth + 'x' + sc.clientHeight;
                if (now !== size && size && (atEnd || atLive)) {
                    sc.querySelectorAll('.chat-turn > .user-container').forEach(fitMsg);
                    if (atEnd) toEnd(true);
                    else toLive(null, true);
                }
                size = now;
            }).observe(sc);
        }
        // The agent's question and the box the user answers it in (keepAsk).
        if ('ResizeObserver' in window) {
            var askRO = new ResizeObserver(keepAsk);
            ['askContainer', 'agentResponseStrip', 'agentContainer'].forEach(function (id) { if (byId(id)) askRO.observe(byId(id)); });
        }
        // The live turn's message box, once its component has mounted it.
        var live = byId('liveTurn');
        if (live) {
            var seen = function () {
                var box = byId('userContainer');
                if (box && !box.dataset.fit) { box.dataset.fit = '1'; watchMsg(box); }
            };
            seen();
            new MutationObserver(seen).observe(live, { childList: true });
        }
        queueFades();
    }

    window.chatScroll = {
        archiveLive: archiveLive,
        addPast: addPast,
        clear: clear,
        toLive: toLive,
        toEnd: toEnd,
        follow: follow,
        keepEnd: keepEnd,
        setLive: setLive,
        setLiveScreen: setLiveScreen,
        setLiveShape: setLiveShape,
        setLiveBot: setLiveBot,
        videoTurn: videoTurn,
        showVideo: function (turn, url) { if (turn) showVideo(turn, url); }
    };

    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', wire);
    } else {
        wire();
    }
})();
