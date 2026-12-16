// =====================================================================
// The Agent screen, live (live_view.css). A run that works on
// the Agent screen shows "LIVE" below its bot (LiveButton in screen.tsx),
// from the run's first picture until the run is over. A click on it opens
// the screen box big, in its own place in the chat: it grows down from where
// it is, to the frame's bottom at most, and shows that screen as a film.
// Right of it, in place of the chain and the tracking progress: what is open
// on that screen. Nothing else of the page is covered. Collapse on the film,
// or a second click on LIVE, closes it again.
//   window.screenLive(on)   the run started, on the Agent screen or not
//                           (chat_input.js); false: it is over (run_reply.js)
//                           or the box is plain again (run_bot.js)
// The film is the backend's own stream of that screen (/api/agent_screen/live,
// ui/service.py): one request that keeps sending pictures, so they do not
// ride on the scripts that drive the page. Where there is none, or it breaks,
// the big box shows the screen box's own pictures, as they come. The list is
// asked from /api/agent_screen/opened while the box is open (a Mac or Windows gives one).
//   window.exchangeDone(on) app_exchange on the Mac's Agent screen (ui/service.py
//                           ask_in_page): an app is on the user's own screen;
//                           Done shows above the chat box, and is the answer.
// Take back, on the Mac's Agent screen: while an app of the user's is lent to
// the agent, "Take back <its name>" stands in the "Agent running…" row above
// the chat box (showLent). One click and it is on their own screen again.
// =====================================================================
(function () {
    'use strict';

    var FILM = '/api/agent_screen/live';
    var OPENED = '/api/agent_screen/opened';
    var ANSWER = '/api/user-answer';              // where Done goes (exchangeDone)
    var LENT = '/api/agent_screen/lent';          // the user's apps that are lent to the agent (showLent)
    var TAKE_BACK = '/api/agent_screen/take_back';
    var LENT_EVERY = 1000;                        // ms between two looks at what is lent
    var MOVE = 460;                               // ms: the box grows, and goes back
    var EASE = 'cubic-bezier(0.22, 1, 0.36, 1)';
    var LIST_EVERY = 1500;                        // ms between two looks at what is open

    function byId(id) { return document.getElementById(id); }

    var turn = byId('liveTurn'), btn = byId('liveBtn'), zone = byId('screenContainer');
    if (!turn || !btn || !zone) return;
    var frame = zone.querySelector('.screenshot-frame'), shot = zone.querySelector('.stream-image');
    var film = zone.querySelector('.live-film'), collapse = byId('liveCollapse');
    var opened = byId('liveOpened'), list = byId('liveOpenedList');
    if (!frame || !shot || !film) return;

    var isOpen = false;
    var moves = [];           // the box growing or going back, while it does
    var asked = 0;            // the size the film was asked in
    var filmTimer = null, listTimer = null, sizeTimer = null;

    function reduced() {
        return !!(window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches);
    }

    // The run's first picture is in: LIVE shows.
    function onShot() {
        if (!turn.classList.contains('agent-screen-live') || !shot.naturalWidth || shot.style.display === 'none') return;
        turn.classList.add('agent-screen-shot');
    }

    function endMoves() {
        var old = moves;
        moves = [];
        old.forEach(function (move) { try { move.cancel(); } catch (e) { /* over already */ } });
    }

    // The screen box has another size in the page now (opened big, or closed
    // again): it goes there from where it was (`wasBox`, and `wasPicture` for
    // the picture inside it), by transform alone, from its top left corner.
    // The picture goes along inside the box: small, it stands a little inside
    // it on the moving background; big, it fills it. `then` runs once it has
    // arrived, at once where nothing moves.
    function move(wasBox, wasPicture, then) {
        var box = zone.getBoundingClientRect(), picture = frame.getBoundingClientRect();
        if (reduced() || !zone.animate || wasBox.width < 2 || box.width < 2 || picture.width < 2) {
            if (then) then();
            return;
        }
        var by = wasBox.width / box.width;
        var inside = (wasPicture.width / wasBox.width) / (picture.width / box.width);
        var how = { duration: MOVE, easing: EASE };
        var mine = [
            zone.animate([{ transform: 'translate(' + (wasBox.left - box.left) + 'px, ' + (wasBox.top - box.top) + 'px) scale(' + by + ')' },
                          { transform: 'translate(0px, 0px) scale(1)' }], how),
            frame.animate([{ transform: 'scale(' + inside + ')' }, { transform: 'scale(1)' }], how)
        ];
        moves = mine;
        mine[0].onfinish = function () {
            if (moves !== mine) return;
            moves = [];
            if (then) then();
        };
    }

    // The film's first picture is in: it shows, over the screenshot.
    function filmIn() {
        if (!film.naturalWidth) return;
        clearInterval(filmTimer);
        filmTimer = null;
        turn.classList.add('has-film');
    }

    // Ask for the film, in the size the box can show: as many pixels as its
    // longer side has, so the picture is sharp there and no bigger.
    function startFilm() {
        var box = zone.getBoundingClientRect();
        asked = Math.ceil(Math.max(box.width, box.height) * (window.devicePixelRatio || 1));
        film.onload = filmIn;
        // No film here, or it broke: the screenshot shows, and takes the box's own pictures.
        film.onerror = function () { turn.classList.remove('has-film'); };
        film.src = FILM + '?edge=' + asked + '&t=' + Date.now();
        clearInterval(filmTimer);
        filmTimer = setInterval(filmIn, 150);     // a film's pictures do not each fire `load`
    }

    function stopFilm() {
        clearInterval(filmTimer);
        filmTimer = null;
        film.onload = film.onerror = null;
        film.removeAttribute('src');              // ends the request: the backend stops sending
        turn.classList.remove('has-film');
    }

    // The open box got bigger (the window was made bigger, the left bar was
    // folded away): the film is asked again, that big, or it would be soft.
    function onSize() {
        clearTimeout(sizeTimer);
        if (!isOpen) return;
        sizeTimer = setTimeout(function () {
            if (!isOpen || moves.length || !turn.classList.contains('has-film')) return;
            var box = zone.getBoundingClientRect();
            if (Math.max(box.width, box.height) * (window.devicePixelRatio || 1) > asked * 1.1) startFilm();
        }, 300);
    }

    // What is open on the Agent screen, one line each. Drawn again only when it changed.
    function showOpened(apps) {
        if (!list) return;
        var names = (Array.isArray(apps) ? apps : []).map(String).filter(Boolean);
        var now = names.join('\n');
        if (list.dataset.now !== now) {
            list.dataset.now = now;
            list.textContent = '';
            names.forEach(function (name) {
                var row = document.createElement('div');
                row.className = 'live-opened-item';
                row.textContent = name;
                list.appendChild(row);
            });
        }
        if (opened) opened.classList.toggle('is-empty', !names.length);
    }

    function askOpened() {
        if (!window.fetch) return;
        fetch(OPENED)
            .then(function (answer) { return answer.ok ? answer.json() : null; })
            .then(function (said) { if (isOpen && said) showOpened(said.apps); })
            .catch(function () { /* the list stays as it is */ });
    }

    function show() {
        if (isOpen || !turn.classList.contains('agent-screen-live') || !turn.classList.contains('agent-screen-shot')) return;
        isOpen = true;
        var wasBox = zone.getBoundingClientRect(), wasPicture = frame.getBoundingClientRect();
        endMoves();
        showOpened([]);
        turn.classList.add('agent-screen-open');
        btn.setAttribute('aria-pressed', 'true');
        startFilm();
        move(wasBox, wasPicture, null);
        askOpened();
        clearInterval(listTimer);
        listTimer = setInterval(askOpened, LIST_EVERY);
        // The turn is taller now: the chat brings it into view, its top on the
        // frame's top at most, so the box ends on the frame's bottom at most.
        if (window.chatScroll) window.chatScroll.toLive();
    }

    // 'back': Collapse, or a second click on LIVE: it goes back to its small
    // size. Anything else: the run is over or the box was cleared, at once.
    function hide(how) {
        if (!isOpen) return;
        isOpen = false;
        clearInterval(listTimer);
        listTimer = null;
        clearTimeout(sizeTimer);
        btn.removeAttribute('aria-pressed');
        var wasBox = zone.getBoundingClientRect(), wasPicture = frame.getBoundingClientRect();
        endMoves();
        turn.classList.remove('agent-screen-open');
        // The chain and the tracking progress were out of the page meanwhile:
        // they measure themselves again, as after a window resize.
        window.dispatchEvent(new Event('resize'));
        if (how === 'back') move(wasBox, wasPicture, stopFilm);
        else stopFilm();
    }

    // The strip above the chat box is one panel with one speed
    // (chat_input.css --strip-speed; popup.tsx reads it: stripSpeed). What
    // stands in its "Agent running…" row, Done and Take back, comes in at that
    // speed (live_view.css) and goes at it here: it fades as it came, then
    // leaves the page. Shown again while it goes (stay), it stays.
    function goAway(el) {
        if (!el || !el.parentNode || el.leaving) return;
        var time = window.stripSpeed ? window.stripSpeed() : 0;
        if (!time || !el.animate) { el.remove(); return; }
        el.classList.add('going');
        var fade = el.leaving = el.animate([{ opacity: 1 }, { opacity: 0 }],
            { duration: time, easing: 'ease', fill: 'forwards' });
        var end = function () {
            if (el.leaving !== fade) return;        // shown again meanwhile
            stay(el);
            el.remove();
        };
        fade.finished.then(end, end);
    }
    function stay(el) {
        if (!el || !el.leaving) return;
        var fade = el.leaving;
        el.leaving = null;
        el.classList.remove('going');
        fade.cancel();
    }

    // app_exchange on the Mac's Agent screen (ui/service.py ask_in_page): an
    // app of the Agent screen is on the user's own screen, for something they
    // do in it themselves. Done, in the middle of "Agent running…" above the
    // chat box, is the answer to the waiting run, and the app
    // then goes back by itself. Not sent, Done can be pressed again.
    var exchangeBtn = null, exchanging = false;
    window.exchangeDone = function (on) {
        if (!on) {
            exchanging = false;
            goAway(exchangeBtn);
            return;
        }
        if (exchanging) return;
        if (!exchangeBtn) {
            exchangeBtn = document.createElement('button');
            exchangeBtn.type = 'button';
            exchangeBtn.className = 'popup-button live-done';     // Yes's look (chat_input/popup/popup.css)
            exchangeBtn.textContent = 'Done';
            exchangeBtn.addEventListener('click', function (e) {
                // Not a double click's second press: Done stands where Yes was.
                if (!exchanging || exchangeBtn.disabled || (e && e.detail > 1)) return;
                exchangeBtn.disabled = true;
                fetch(ANSWER, {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify({ pick: 1, text: 'Done' })
                }).then(function () { window.exchangeDone(false); })
                    .catch(function (err) {
                        console.error('Error sending Done:', err);
                        exchangeBtn.disabled = false;
                    });
            });
        }
        exchanging = true;
        stay(exchangeBtn);
        exchangeBtn.disabled = false;
        // The run's row shown: a question still up in the strip slides away.
        var strip = byId('agentResponseStrip');
        if (strip && strip.classList.contains('asking') && window.hideUserChoice) window.hideUserChoice();
        if (strip) strip.classList.add('active');
        ((strip && strip.querySelector('.strip-run')) || strip || document.body).appendChild(exchangeBtn);
    };

    // An app that is with the user holds the run on its question till Done:
    // another chat leaves it waiting, as it does a question still in the box
    // (chat.js).
    var questionWaiting = window.questionWaiting;
    window.questionWaiting = function () { return exchanging || !!(questionWaiting && questionWaiting()); };

    // Take back, on the Mac's Agent screen. An app of the user's that the agent
    // took (app_exchange take) is lent to it until the agent gives it back,
    // the user takes it back, or the run ends. While it is lent, "Take back
    // <its name>" stands at the right end of the "Agent running…" row above
    // the chat box, one button for each such app, coming and going at the
    // strip's one speed, as Done does (goAway). One click, no question: the
    // app is on the user's own screen again, in front, and theirs; the run
    // goes on without it (ui/service.py /api/agent_screen/take_back). Which
    // apps are lent is asked from /api/agent_screen/lent while the run goes,
    // as the agent gives one back by itself too.
    var backs = null, lentTimer = null, lentNow = '';
    function showLent(apps) {
        var lent = (Array.isArray(apps) ? apps : []).filter(function (app) { return app && app.pid; });
        var now = lent.map(function (app) { return app.pid + ':' + app.name; }).join('\n');
        if (now === lentNow) return;
        lentNow = now;
        if (!lent.length) {
            goAway(backs);
            return;
        }
        if (!backs) {
            backs = document.createElement('span');
            backs.className = 'live-backs';
        }
        stay(backs);
        backs.textContent = '';
        lent.forEach(function (app) {
            var name = String(app.name || 'app');
            var one = document.createElement('button');
            one.type = 'button';
            one.className = 'popup-button popup-no live-back';      // No's look (chat_input/popup/popup.css)
            one.textContent = 'Take back ' + name;
            one.title = 'Bring ' + name + ' back to your screen. The agent goes on without it.';
            one.addEventListener('click', function (e) {
                // Not a double click's second press.
                if (one.disabled || (e && e.detail > 1)) return;
                one.disabled = true;
                fetch(TAKE_BACK, {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify({ pid: app.pid })
                }).then(function (answer) { return answer.json(); })
                    .then(function (said) {
                        if (!said || !said.ok) {
                            // Not moved: it can be pressed again.
                            console.error('Take back:', said && said.why);
                            one.disabled = false;
                        }
                        askLent();
                    })
                    .catch(function (err) {
                        console.error('Error taking the app back:', err);
                        one.disabled = false;
                    });
            });
            backs.appendChild(one);
        });
        var strip = byId('agentResponseStrip'), row = strip && strip.querySelector('.strip-run');
        if (row && backs.parentNode !== row) row.appendChild(backs);
    }
    function askLent() {
        if (!window.fetch) return;
        fetch(LENT)
            .then(function (answer) { return answer.ok ? answer.json() : null; })
            .then(function (said) { if (lentTimer && said) showLent(said.apps); })
            .catch(function () { /* the buttons stay as they are */ });
    }
    function watchLent(on) {
        clearInterval(lentTimer);
        lentTimer = null;
        if (on) {
            lentTimer = setInterval(askLent, LENT_EVERY);
            askLent();
        } else showLent([]);
    }

    window.screenLive = function (on) {
        turn.classList.remove('agent-screen-shot');
        turn.classList.toggle('agent-screen-live', !!on);
        watchLent(!!on);
        if (on) onShot(); else hide('end');
    };

    shot.addEventListener('load', onShot);
    btn.addEventListener('click', function () { if (isOpen) hide('back'); else show(); });
    if (collapse) collapse.addEventListener('click', function () { hide('back'); });
    if (window.ResizeObserver) new ResizeObserver(onSize).observe(zone);
    else window.addEventListener('resize', onSize);
})();
