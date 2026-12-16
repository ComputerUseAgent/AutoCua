// =====================================================================
// The mode's bot when a mode is picked (mode_bot.css): Computer use, Browser,
// Mobile use and Coder, each its own (ui/bots/<bot>*.webp; Coder's is
// the CoderUse bot). It peeks out from behind the left bar: it slides out
// till half of it shows past the bar's right edge, its waist level with the
// chat box's top edge, and wakes and blinks as the splash's hero does
// (intro_animation.tsx). A new chat has its mode's bot out without a pick
// (Computer use's: a new chat starts on it), when the app has started and
// after New chat. In a fresh chat (nothing sent yet) it stays there,
// blinking now and then (bot_blink.js), and slides with the bar's edge when
// the bar collapses (mode_bot.css). In a chat with turns it goes back behind
// the bar instead. Another mode picked: it goes back behind the bar and that
// mode's bot comes out. When its chat's run starts it goes back behind the bar
// too, and the run's bot comes in at its own place the way this one came out,
// from its left, small (chain_bot.js; Coder: beside its terminal box,
// cli_container/coder_card.js): no move from here over to there. Any other
// task sent or opening a saved chat sends it back behind the bar.
// It fires 'modebot:out' (detail {kind}) as a bot starts out from behind
// the bar: a mode picked waves then (chat_input.tsx).
//   window.modeBot.enter(kind)   a mode was picked: 'computer', 'browser', 'mobile', 'coder'
//   window.modeBot.hide()        away (a task sent, a chat opened)
//   window.modeBot.ready(kind)   a fresh chat's bot, as kind's?
//   window.modeBot.handOver(done, after)  its chat's run started: back behind the bar,
//                                and done() brings the run's bot in (chain_bot.js)
//   window.modeBot.comeIn(el)    a bot's way in, from its left: the run's bot's too
//   window.modeBot.drop()        its run does not start: away
// =====================================================================
(function () {
    'use strict';

    // Each mode's bot and the rows under its sweater's hem, of the images' 1224
    // (its waist is level with the chat box's top edge; == the screen stage's numbers).
    var BOTS = {
        computer: { img: 'computeruse', hem: 65 },
        browser: { img: 'webuse', hem: 44 },
        mobile: { img: 'mobileuse', hem: 70 },
        coder: { img: 'coderuse', hem: 70 }
    };
    var OUT = 700;                             // out from behind the bar, till half shows
    var BACK = 450;                            // back behind it
    var FADE = 250;                            // in as it starts out, away as it ends back
    var WAKE_AT = 320, WAKE = 600;             // the eyes open (the splash's hero's)
    var BLINK_AT = 1120, BLINK = 300;          // and blink
    var REST_AT = 1500;                        // then it stays (a fresh chat) or goes back
    var HIDDEN = 'translateX(-50%)';           // all of it behind the bar's edge
    var EASE_SETTLE = 'cubic-bezier(0.16, 1, 0.3, 1)';
    var EASE_IN = 'cubic-bezier(0.32, 0, 0.67, 0)';
    var EASE_OUT = 'cubic-bezier(0.33, 1, 0.68, 1)';

    var anims = [], timer = null, leaving = false, glide = null;
    var lastMode = '';                         // the picker's mode (picked or set), to tell a re-pick
    var stay = false;                          // its chat is fresh: it stays out
    var handing = null;                        // its run started: the run's bot's way in, not called yet
    var next = null;                           // a mode picked while a bot goes back: out next

    function reduced() {
        return !!(window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches);
    }

    // A fresh chat: nothing sent and nothing opened yet.
    function fresh() {
        var msg = document.getElementById('userContainer');
        return !window.currentSessionId && !document.querySelector('#chatPast > .chat-turn')
            && (!msg || msg.classList.contains('is-empty'));
    }

    function find() {
        var host = document.getElementById('modeBot');
        if (!host) return null;
        var bot = host.querySelector('.mb-bot');
        return { host: host, bot: bot, body: bot.querySelector('.mb-bot-body'), eyes: bot.querySelector('.mb-eyes') };
    }

    // Its place: a layer of its own over the page (mode_bot.css), in front of
    // the frame and the chat box, under the left bar.
    function parts() {
        var p = find();
        if (p) return p;
        var host = document.createElement('div');
        host.id = 'modeBot';
        host.setAttribute('aria-hidden', 'true');
        host.innerHTML = '<div class="mb-bot"><div class="mb-bot-body">' +
            '<img alt=""><img class="mb-eyes" alt=""><img alt="">' +
            '</div></div>';
        document.body.appendChild(host);
        window.addEventListener('resize', function () { place(find()); });
        return find();
    }

    // Its waist level with the chat box's top edge, where it stood on the box
    // before: the top of the box's column (the strip over the text box), 2px
    // in. Measured when it comes out and when the window is resized.
    function place(p) {
        if (!p || !p.host.classList.contains('on') || handing) return;
        var strip = document.getElementById('agentResponseStrip');
        var edge = (strip && strip.getClientRects().length) ? strip
            : document.querySelector('#chatWrapper .input-area-wrapper');
        if (!edge) return;
        var h = p.host.offsetHeight;
        var hem = h * (parseFloat(p.host.style.getPropertyValue('--mb-hem')) || 65) / 1224;
        var top = edge.getBoundingClientRect().top + 2;
        p.host.style.setProperty('--mb-bottom', (document.documentElement.clientHeight - top - hem) + 'px');
    }

    function clear() {
        clearTimeout(timer);
        anims.forEach(function (a) { a.cancel(); });
        anims = [];
    }

    // The eyes' one animation (the splash's wake()): open out of a line, then blink.
    function wake(eyes) {
        var span = BLINK_AT + BLINK - WAKE_AT;
        function key(t, open, easing) {
            return { offset: (t - WAKE_AT) / span, opacity: 1, transform: 'scaleY(' + open + ')', easing: easing || 'linear' };
        }
        return eyes.animate([
            { offset: 0, opacity: 0, transform: 'scaleY(0.06)', easing: EASE_OUT },
            key(WAKE_AT + WAKE, 1),
            key(BLINK_AT, 1, 'ease-in'), key(BLINK_AT + 0.45 * BLINK, 0.1),
            key(BLINK_AT + 0.51 * BLINK, 0.1, 'ease-out'), key(BLINK_AT + BLINK, 1)
        ], { delay: WAKE_AT, duration: span, fill: 'both' });
    }

    // Out: the entrance is over.
    function landed(p) {
        clear();
        p.bot.style.transform = '';
        p.bot.classList.add('home');
    }

    // A fresh chat's run started (chain_bot.js): is it this chat's bot (coming
    // out, or out) as that run's bot?
    function ready(kind) {
        var p = find();
        return !!p && p.host.classList.contains('on') && stay
            && !leaving && !handing && p.host.dataset.kind === kind;
    }

    // Then the run's bot comes in at its own place, from its left (comeIn),
    // and this one goes back behind the bar, as it does when another mode is
    // picked: no move from here over to there (owner, 2026-12-16: the flight
    // over showed a glitch on the way). done() brings the run's bot in. With
    // `after` (an Agent screen run) both wait till that is done (the screen
    // is up): macOS adding the Agent screen's display stopped the whole
    // screen for about 0.3 s (measured 2026-12-14), and a move jumps in that
    // stop. Till then it stays as it is, and goes on blinking. Cut short
    // meanwhile (a mode picked, New chat, a chat opened), the run's bot
    // comes in at once.
    function handOver(done, after) {
        handing = done;
        function then() { if (handing === done) release(); }
        if (after) after.then(then, then);
        else release();
    }

    function release() {
        var done = handing;
        handing = null;
        if (!done) return;
        leave();
        done();
    }

    // A bot's way in, from its left: the move and the fade this one comes
    // out from behind the bar with (out), on `el`, a bot that stands in its
    // place. The run's bot comes in with it too, small (chain_bot.js,
    // coder_card.js). Gives its animations, the move first; none with
    // movement turned off.
    function comeIn(el) {
        if (reduced()) return [];
        return [
            el.animate([{ transform: HIDDEN }, { transform: 'none' }], { duration: OUT, easing: EASE_SETTLE }),
            // never there all at once
            el.animate([{ opacity: 0 }, { opacity: 1 }], { duration: FADE, easing: 'ease-out' })
        ];
    }

    // The run it was kept for does not start (Stop came first, a start
    // error): it goes. Waiting for its run's Agent screen, it goes when that
    // is up, as that run's bot comes in.
    function drop() {
        if (!handing) hide();
    }

    // Away (a task sent, a chat opened, New chat, a mode with no bot): back
    // behind the bar, and no other comes out after it.
    function hide() {
        next = null;
        leave();
    }

    // Back behind the bar (once) from wherever it is, then gone; the mode
    // picked meanwhile comes out then (next). Its run's bot not in yet
    // (handing): that comes in now.
    function leave() {
        var p = find();
        clearTimeout(timer);
        if (handing) return release();
        if (!p || !p.host.classList.contains('on') || leaving) return;
        leaving = true;
        if (reduced()) return gone(p);
        var at = getComputedStyle(p.bot).transform;
        if (glide) glide.cancel();
        var back = p.bot.animate([{ transform: at }, { transform: HIDDEN }],
                                 { duration: BACK, easing: EASE_IN, fill: 'forwards' });
        anims.push(back);
        // and fades away as it ends there, so it never goes all at once (out)
        anims.push(p.bot.animate([{ opacity: 1 }, { opacity: 0 }],
                                 { delay: BACK - FADE, duration: FADE, easing: 'ease-in', fill: 'forwards' }));
        back.onfinish = function () { gone(p); };
    }

    function gone(p) {
        var kind = next;
        next = null;
        off(p);
        if (kind) out(p, kind);
    }

    function off(p) {
        clear();
        leaving = false;
        p.host.classList.remove('on');
        p.bot.classList.remove('home');
        p.bot.style.transform = '';
        p.eyes.style.removeProperty('transform');
    }

    function use(p, kind) {
        var b = BOTS[kind];
        var files = [b.img, b.img + '-eyes', b.img + '-shine'];
        var imgs = p.bot.querySelectorAll('img');
        for (var i = 0; i < imgs.length && i < files.length; i++) {
            var src = 'bots/' + files[i] + '.webp';
            if (imgs[i].getAttribute('src') !== src) imgs[i].setAttribute('src', src);
        }
        p.host.style.setProperty('--mb-hem', String(b.hem));
        p.host.dataset.kind = kind;
    }

    // Out from behind the bar: from all of it behind the bar's edge till half
    // shows, waking meanwhile. Then, in a fresh chat, it stays out (a task
    // sent meanwhile keeps it for its run, chat_input.js; a chat opened or
    // New chat sends it back); in a chat with turns it goes back.
    function out(p, kind) {
        clear();
        leaving = false;
        use(p, kind);
        p.bot.classList.remove('home');
        p.bot.style.transform = '';
        p.eyes.style.removeProperty('transform');
        p.host.classList.add('on');
        place(p);
        stay = fresh();
        document.dispatchEvent(new CustomEvent('modebot:out', { detail: { kind: kind } }));
        if (reduced()) {
            if (stay) landed(p);
            else off(p);
            return;
        }
        // Its half behind the bar shows blurred through it (left_bar.css): it
        // fades in as it starts out, so it is never there all at once.
        var came = comeIn(p.bot);
        glide = came[0];
        anims.push(came[0], came[1]);
        anims.push(wake(p.eyes));
        timer = setTimeout(function () {
            if (stay) landed(p);
            else leave();
        }, REST_AT);
    }

    function enter(kind) {
        if (handing) release();
        if (!BOTS[kind]) return hide();
        var p = parts();
        if (!p) return;
        if (!p.host.classList.contains('on')) return out(p, kind);
        // A bot out already (or on its way out or back): back behind the bar
        // first, then this one comes out.
        next = kind;
        leave();
    }

    // A new chat's bot without a pick: the mode the picker is on (a new chat
    // is Computer use, chat.js), out by the bar. Out already as that mode's:
    // it stays.
    function home() {
        var wrap = document.getElementById('agentModeWrap');
        var mode = (wrap && wrap.dataset.mode) || lastMode;
        if (!BOTS[mode] || !fresh()) return;
        var p = find();
        if (p && p.host.classList.contains('on') && !leaving && !handing && p.host.dataset.kind === mode) {
            stay = true;
            return;
        }
        enter(mode);
    }

    // The app started: its first chat's bot comes out once the splash is gone
    // (script.js fades it out on 'splashDone', then removes it); with no
    // splash, at once.
    function homeAfterSplash() {
        var tries = 0;
        (function wait() {
            if (document.getElementById('splashOverlay') && tries++ < 40) return setTimeout(wait, 100);
            home();
        })();
    }
    window.addEventListener('message', function (e) {
        if (e.data === 'splashDone') homeAfterSplash();
    });

    // A mode picked in the menu (agent_mode.js; every pick, not the silent
    // sets below). On the next frame: leaving Coder takes its stage away
    // in its own listener first (cli_stage.js), and the bot's place shows only then.
    // Coder at once: its chat is there in the same moment (cli_stage.js).
    // Coder picked again while it is already the mode: nothing (its chat
    // stays as it is; the old Coder bot did the same).
    document.addEventListener('agentmode:changed', function (e) {
        var mode = (e.detail || {}).mode, was = lastMode;
        lastMode = mode || '';
        if (!BOTS[mode]) return hide();
        if (mode === 'coder') {
            if (was !== 'coder') enter(mode);
            return;
        }
        requestAnimationFrame(function () { enter(mode); });
    });
    document.addEventListener('agentmode:ready', function () {
        var wrap = document.getElementById('agentModeWrap');
        lastMode = (wrap && wrap.dataset.mode) || '';
        if (!document.getElementById('splashOverlay')) home();
    });
    // The menu set without a pick (a reopened chat's lock, New chat): the
    // bot in a fresh chat becomes that mode's (back behind the bar and that
    // one out, as on a pick), or goes. A frame later: New chat sets it too,
    // and says so (chat:new) right after.
    document.addEventListener('agentmode:set', function (e) {
        var mode = (e.detail || {}).mode;
        if (mode) lastMode = mode;
        requestAnimationFrame(function () {
            var p = find();
            if (!p || !p.host.classList.contains('on') || leaving || handing) return;
            if (!BOTS[mode] || !fresh()) hide();
            else if (p.host.dataset.kind !== mode) enter(mode);
        });
    });
    // A saved chat opened: no longer a fresh chat.
    document.addEventListener('chat:opened', hide);
    // New chat: its mode's bot comes out (after the set above).
    document.addEventListener('chat:new', function () {
        requestAnimationFrame(home);
    });

    window.modeBot = { enter: enter, hide: hide, ready: ready, handOver: handOver, comeIn: comeIn, drop: drop };
})();
