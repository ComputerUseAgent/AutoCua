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
// mode's bot comes out. When its chat's run starts it comes out and goes over
// to the run's bot's place itself and is the run's bot there (chain_bot.js;
// Coder: beside its terminal box, cli_container/coder_card.js). Any other
// task sent or opening a saved chat sends it back behind the bar.
// It fires 'modebot:intro-end' when its entrance is over (out, on its way
// over, or going back).
//   window.modeBot.enter(kind)   a mode was picked: 'computer', 'browser', 'mobile', 'coder'
//   window.modeBot.hide()        away (a task sent, a chat opened)
//   window.modeBot.ready(kind)   a fresh chat's bot, as kind's?
//   window.modeBot.flyTo(to, done)  then over to to's place (chain_bot.js)
//   window.modeBot.retarget(rect, by)  the run ended on the way: on to its place's new spot
//   window.modeBot.drop()        its run does not start: away (not mid-flight)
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
    var FLY = 1100;                            // over to the run's bot's place (== chain_bot.js DOCK)
    var HIDDEN = 'translateX(-50%)';           // all of it behind the bar's edge
    var EASE_SETTLE = 'cubic-bezier(0.16, 1, 0.3, 1)';
    var EASE_IN = 'cubic-bezier(0.32, 0, 0.67, 0)';
    var EASE_EXPO = 'cubic-bezier(0.87, 0, 0.13, 1)';
    var EASE_OUT = 'cubic-bezier(0.33, 1, 0.68, 1)';
    var SHAPE = 884 / 1224;                    // the bot images' shape (mode_bot.css, chain_bot.css)
    var EYE_LINE = 0.247;                      // the eyes' line, from the top (mode_bot.css)
    var SVG = 'http://www.w3.org/2000/svg';

    var anims = [], timer = null, leaving = false, glide = null, flight = null;
    var lastMode = '';                         // the picker's mode (picked or set), to tell a re-pick
    var stay = false;                          // its chat is fresh: it stays out
    var handing = null;                        // while it flies over: the run's bot's take-over
    var aim = null, flew = 0;                  // where it flies to, and since when
    var next = null;                           // a mode picked while a bot goes back: out next
    var copy = null, drawn = null;             // its copy that flies (fly), and where it was drawn last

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

    // The entrance is over: Coder's chat comes back (cli_stage.css) and says
    // hello (cli_stage.js).
    function introEnd() {
        document.body.classList.remove('mode-fresh');
        if (!document.body.classList.contains('mode-intro')) return;
        document.body.classList.remove('mode-intro');
        document.dispatchEvent(new CustomEvent('modebot:intro-end'));
    }

    // Out: the entrance is over.
    function landed(p) {
        clear();
        p.bot.style.transform = '';
        p.bot.classList.add('home');
        introEnd();
    }

    // A fresh chat's run started (chain_bot.js): is it this chat's bot (coming
    // out, or out) as that run's bot?
    function ready(kind) {
        var p = find();
        return !!p && p.host.classList.contains('on') && stay
            && !leaving && !handing && p.host.dataset.kind === kind;
    }

    // Then it goes over to the run's bot's place itself (to: that bot, laid
    // out there unseen) with the move the run's bot makes to the container's
    // left, from wherever it is, out from behind the bar on the way (its wake
    // goes on meanwhile). There the run's bot takes over: done(where it is).
    // Cut short (a mode picked, New chat, a chat opened), the run's bot takes
    // over from wherever it is.
    function flyTo(to, done) {
        var p = find();
        var from = p.bot.getBoundingClientRect();
        clearTimeout(timer);
        if (glide) glide.cancel();
        handing = done;
        flew = performance.now();
        p.bot.style.transform = '';
        // Its eyes stay open on the way, and no blink starts (bot_blink.js).
        p.bot.classList.add('home', 'flying');
        introEnd();
        fly(p, from, to.getBoundingClientRect(), FLY, EASE_EXPO);
    }

    // The run ended on the way (chain_bot.js toReply): its place (rect) may
    // have moved (a screen box gone), and the chat is about to glide up by
    // `by` to the reply's end. It goes on from where it is to where its place
    // will be, in the time left, no stop.
    function retarget(rect, by) {
        var p = find();
        if (!handing || !p || !flight) return;
        var at = { left: rect.left, bottom: rect.bottom - by, height: rect.height };
        if (aim && Math.abs(at.left - aim.left) < 1 && Math.abs(at.bottom - aim.bottom) < 1
            && Math.abs(at.height - aim.height) < 1) return;
        var from = drawn || p.bot.getBoundingClientRect();
        flight.onfinish = null;
        flight.cancel();
        fly(p, from, at, Math.max(400, FLY - (performance.now() - flew)), EASE_OUT);
    }

    // The move: from one rect to another, then the run's bot takes over
    // (release). An SVG copy of it in its layer draws it each frame at its
    // true size and place (mode_bot.css .mb-copy), the bot itself unseen
    // meanwhile. (A transform shrank its big picture about 6 times on the
    // GPU with no smoothing: it shimmered as it slowed down and changed look
    // when the run's bot took over.) Both ends are on whole device pixels,
    // where the page draws a bot, so its first and last frames are the bots
    // themselves.
    function fly(p, from, at, duration, easing) {
        aim = at;
        if (reduced() || !from.height || !at.height) return release();
        var dpr = window.devicePixelRatio || 1;
        function snap(v) { return Math.round(v * dpr) / dpr; }
        function ends(r) {
            return { l: snap(r.left), t: snap(r.bottom - r.height), r: snap(r.left + r.height * SHAPE), b: snap(r.bottom) };
        }
        var f = ends(from), e = ends(at);
        var x0 = Math.floor(Math.min(f.l, e.l)) - 1, y0 = Math.floor(Math.min(f.t, e.t)) - 1;
        var x1 = Math.ceil(Math.max(f.r, e.r)) + 1, y1 = Math.ceil(Math.max(f.b, e.b)) + 1;
        var srcs = p.bot.querySelectorAll('img');
        if (!copy) {
            copy = document.createElementNS(SVG, 'svg');
            copy.setAttribute('class', 'mb-copy');
            for (var i = 0; i < srcs.length; i++) {
                var im = document.createElementNS(SVG, 'image');
                im.setAttribute('preserveAspectRatio', 'none');
                copy.appendChild(im);
            }
        }
        if (copy.parentNode !== p.host) p.host.appendChild(copy);
        // Over the page's rect (x0, y0) to (x1, y1), placed in its layer, so it
        // moves with it as the bot does (the bar collapsing meanwhile).
        var host = p.host.getBoundingClientRect();
        copy.style.left = (x0 - host.left) + 'px';
        copy.style.top = (y0 - host.top) + 'px';
        copy.setAttribute('width', x1 - x0);
        copy.setAttribute('height', y1 - y0);
        copy.setAttribute('viewBox', x0 + ' ' + y0 + ' ' + (x1 - x0) + ' ' + (y1 - y0));
        var ims = copy.children, eyes = null;
        for (var j = 0; j < ims.length; j++) {
            ims[j].setAttribute('href', srcs[j].currentSrc || srcs[j].src);
            if (srcs[j] === p.eyes) eyes = ims[j];
        }
        // Its clock: an animation with no effect, eased as the move.
        var move = flight = new Animation(new KeyframeEffect(null, null,
            { duration: duration, easing: easing, fill: 'forwards' }), document.timeline);
        anims.push(move);
        function draw() {
            var k = move.effect.getComputedTiming().progress;
            if (k == null) k = 1;
            var l = f.l + (e.l - f.l) * k, t = f.t + (e.t - f.t) * k;
            var w = f.r + (e.r - f.r) * k - l, h = f.b + (e.b - f.b) * k - t;
            drawn = { left: l, top: t, right: l + w, bottom: t + h, width: w, height: h };
            for (var i = 0; i < ims.length; i++) {
                ims[i].setAttribute('x', l);
                ims[i].setAttribute('y', t);
                ims[i].setAttribute('width', w);
                ims[i].setAttribute('height', h);
            }
            // The eyes as the bot's are now (waking, or a blink ending): their
            // opacity, and squeezed about their line.
            if (eyes) {
                var cs = getComputedStyle(p.eyes), m = cs.transform, sy = 1;
                if (m && m !== 'none') sy = parseFloat(m.slice(m.indexOf('(') + 1).split(',')[3]);
                var cy = t + EYE_LINE * h;
                eyes.setAttribute('opacity', cs.opacity);
                if (sy === 1) eyes.removeAttribute('transform');
                else eyes.setAttribute('transform', 'translate(0 ' + cy + ') scale(1 ' + sy + ') translate(0 ' + (-cy) + ')');
            }
        }
        draw();
        p.host.classList.add('copy-on');
        (function frame() {
            requestAnimationFrame(function () {
                if (flight !== move || move.playState !== 'running') return;
                draw();
                frame();
            });
        })();
        move.onfinish = function () { draw(); release(); };
        move.play();
    }

    function release() {
        var p = find(), done = handing;
        handing = null;
        if (!p || !done) return;
        var at = drawn || p.bot.getBoundingClientRect();
        off(p);
        done(at);
    }

    // The run it was kept for does not start (Stop came first, a start
    // error): it goes. Already on its way over, it lands as that run's bot.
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
    // picked meanwhile comes out then (next). Flying over, the run's bot
    // takes over from where it is instead.
    function leave() {
        var p = find();
        clearTimeout(timer);
        if (handing) return release();
        if (!p || !p.host.classList.contains('on') || leaving) return;
        leaving = true;
        if (!next) introEnd();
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
        p.bot.classList.remove('home', 'flying');
        p.bot.style.transform = '';
        p.host.classList.remove('copy-on');
        drawn = null;
        p.eyes.style.removeProperty('transform');
        introEnd();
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
        if (reduced()) {
            if (stay) landed(p);
            else off(p);
            return;
        }
        document.body.classList.add('mode-intro');
        // a fresh chat's entrance: Coder's chat waits for it (cli_stage.css)
        document.body.classList.toggle('mode-fresh', stay);
        glide = p.bot.animate([{ transform: HIDDEN }, { transform: 'none' }],
                              { duration: OUT, easing: EASE_SETTLE });
        anims.push(glide);
        // Its half behind the bar shows blurred through it (left_bar.css): it
        // fades in as it starts out, so it is never there all at once.
        anims.push(p.bot.animate([{ opacity: 0 }, { opacity: 1 }], { duration: FADE, easing: 'ease-out' }));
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
        // first, then this one comes out. Coder's chat waits for it from now.
        next = kind;
        if (!reduced()) {
            document.body.classList.add('mode-intro');
            document.body.classList.toggle('mode-fresh', fresh());
        }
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
    // Coder at once: its chat comes up in the same moment (cli_stage.js) and
    // waits for the bot from its first frame (cli_stage.css).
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

    window.modeBot = { enter: enter, hide: hide, ready: ready, flyTo: flyTo, retarget: retarget, drop: drop };
})();
