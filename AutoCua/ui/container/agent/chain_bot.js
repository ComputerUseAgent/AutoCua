// =====================================================================
// The run's bot (chain_bot.css), for Computer use, Browser and iOS runs,
// each its own (ui/bots/<bot>*.webp). It is an item of the live turn's grid,
// in the bottom container's row, made here on first need. When the run
// starts (chat_input.js, once the backend says 'started') it is simply there
// (owner, 2026-10-17: no entrance), outside the container on its left, its
// top on the container's top: the place and size of the reply's bot
// (run_reply.css). When the run ends it stays there: beside the reply, or
// beside a Computer use run's video with the reply under it. It blinks now and then
// like the bot pages (bot_blink.js). The container makes room on its left
// from the moment the task is sent (reserve), so nothing jumps. In a fresh
// chat the mode's bot stands out by the left bar (chat_input/mode_bot.js):
// then that one goes back behind the bar, and this one comes in here, in its
// place, the way that one came out: from its left, with the same fade, small
// (owner, 2026-12-16: no flight from there over to here).
//   window.chainBot.reserve()     a run's task was sent: room on the left
//   window.chainBot.enter(kind, after)   the run started: 'computer', 'browser',
//                                 'mobile'; in a fresh chat it comes in once
//                                 `after` (a promise, or null: at once) is done
//   window.chainBot.toReply()     the run ended: to its place beside the reply
//   window.chainBot.stop()        back to the plain container (resetChatUi)
// =====================================================================
(function () {
    'use strict';

    var BOTS = { computer: 'computeruse', browser: 'webuse', mobile: 'mobileuse' };
    var DOCK = 1100;                                     // a move to its place
    var EASE_EXPO = 'cubic-bezier(0.87, 0, 0.13, 1)';    // the splash's "inOutExpo"

    var flight = null;
    var slide = null, fade = null;   // its way in (mode_bot.js comeIn), while that runs
    var hand = 0;                 // each run's own: a stopped run's bot never comes in

    function parts() {
        var turn = document.getElementById('liveTurn');
        if (!turn) return null;
        var bot = turn.querySelector(':scope > .chain-bot');
        if (!bot) {
            bot = document.createElement('div');
            bot.className = 'chain-bot';
            bot.setAttribute('aria-hidden', 'true');
            bot.innerHTML = '<div class="chain-bot-body"><img alt=""><img class="eyes" alt=""><img alt=""></div>';
            turn.appendChild(bot);
        }
        return { turn: turn, bot: bot, eyes: bot.querySelector('.eyes') };
    }

    function reduced() {
        return !!(window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches);
    }

    // In its place as it is laid out: its way in, if that still runs, is
    // over. Its move only, when it moves on from where it is (dock): its
    // fade goes on, so it is never there all at once.
    function here(moveOnly) {
        if (slide) slide.cancel();
        slide = null;
        if (moveOnly) return;
        if (fade) fade.cancel();
        fade = null;
    }

    // To where it is laid out now, by transform alone, from where it was.
    function dock(p, from) {
        if (flight) flight.cancel();
        flight = null;
        here(true);
        var to = p.bot.getBoundingClientRect();
        if (reduced() || !from.height || !to.height) return;
        flight = p.bot.animate([
            { transform: 'translate(' + (from.left - to.left) + 'px, ' + (from.top - to.top) + 'px) scale(' + (from.height / to.height) + ')' },
            { transform: 'none' }
        ], { duration: DOCK, easing: EASE_EXPO });
    }

    window.chainBot = {
        reserve: function () {
            var p = parts();
            if (p) p.turn.classList.add('cb-room');
        },
        enter: function (kind, after) {
            var p = parts();
            if (!p) return;
            // The mode's bot is handing over to it already (a second start
            // answer, a stopped run's late one): it comes in as this run's bot.
            if (p.bot.classList.contains('cb-wait')) return;
            if (flight) flight.cancel();
            here();
            var mine = ++hand;
            var img = BOTS[kind] || BOTS.computer;
            var files = [img, img + '-eyes', img + '-shine'];
            var imgs = p.bot.querySelectorAll('img');
            for (var i = 0; i < imgs.length && i < files.length; i++) {
                var src = 'bots/' + files[i] + '.webp';
                if (imgs[i].getAttribute('src') !== src) imgs[i].setAttribute('src', src);
            }
            p.eyes.style.removeProperty('transform');
            p.turn.classList.add('cb-room', 'cb-on');
            p.bot.classList.add('docked');
            // A fresh chat's bot stands out by the left bar: that one goes
            // back behind the bar, and this one, unseen till then, comes in
            // here from its left, as that one came out (mode_bot.js).
            if (window.modeBot && window.modeBot.ready(kind)) {
                p.bot.classList.add('cb-wait');
                window.modeBot.handOver(function () {
                    if (mine !== hand) return;
                    p.bot.classList.remove('cb-wait');
                    var came = window.modeBot.comeIn(p.bot);
                    slide = came[0] || null;
                    fade = came[1] || null;
                }, after);
            }
        },
        // The run ended (run_reply.js): called before its reply comes in (a
        // Browser or iOS screen box goes), the function it gives back after.
        // The bot stays, or goes from where it was to its place: one bot,
        // nothing jumps.
        toReply: function () {
            var turn = document.getElementById('liveTurn');
            if (!turn || !turn.classList.contains('cb-on')) return null;
            var p = parts(), from = p.bot.getBoundingClientRect();
            return function () {
                // Not in yet (the mode's bot has not handed over): it comes
                // in at its place, wherever that is then.
                if (p.bot.classList.contains('cb-wait')) return;
                var now = p.bot.getBoundingClientRect();
                if (Math.abs(now.top - from.top) < 0.5 && Math.abs(now.left - from.left) < 0.5) return;   // it stays put
                dock(p, from);
            };
        },
        stop: function () {
            var p = parts();
            if (flight) flight.cancel();
            flight = null;
            here();
            hand++;
            if (!p) return;
            p.turn.classList.remove('cb-room', 'cb-on');
            p.bot.classList.remove('docked', 'cb-wait');
            p.eyes.style.removeProperty('transform');
        }
    };
})();
