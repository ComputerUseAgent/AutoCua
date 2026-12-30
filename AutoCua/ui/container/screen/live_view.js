// =====================================================================
// The Agent screen, live (live_view.css). A run that works on
// the Agent screen shows "LIVE" below its bot (LiveButton in screen.tsx),
// from the run's first picture until the run is over. A click on it opens
// the screen box big, in its own place in the chat: it grows down from where
// it is, to the frame's bottom at most, and shows that screen as a film.
// Right of it, in place of the tool line and the tracking progress: what is open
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
//   window.screenHands(on)  push_screen on Linux's Agent screen (ui/service.py
//                           ask_in_page): the Agent screen is with the user. It
//                           fills the page, takes their mouse and keyboard,
//                           and its white button is Done.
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
        // The tracking progress was out of the page meanwhile: it measures
        // itself again, as after a window resize.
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
    window.questionWaiting = function () { return exchanging || handsOn || !!(questionWaiting && questionWaiting()); };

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

    // push_screen on Linux's Agent screen (ui/service.py ask_in_page): the
    // Agent screen is with the user, for one thing they do there themselves.
    // An app that runs there cannot come onto their own screen (it is another
    // display server's), so the page shows them that screen instead: it fills
    // the page, over everything, as a film of its own, as sharp as the page
    // can show it (the window goes full screen for it, desktop/main.js), and
    // what their mouse and keyboard do on that picture is sent to the Agent
    // screen (HANDS), in the order they did it. The white button under the
    // picture is Windows' own (handsVisit below): a click on it is Done, the
    // answer to the waiting run, and the screen is the agent's again. So is
    // Ctrl+Alt+Backspace, as on Windows. The page's edges glow meanwhile, as
    // the screen's do there (live_view.css). Ctrl+V brings
    // the text of their own clipboard along: the Agent screen has a clipboard
    // of its own. Another chat leaves the run waiting, as it does a question
    // still in the box (questionWaiting above).
    var HANDS = '/api/agent_screen/hands';
    // Keys that are no press of their own for the Agent screen: the held keys
    // and the locks, and the keys a character is put together with (a dead
    // key, an input method), which must go on to the page's text box.
    var HANDS_PASSED = { Shift: 1, Control: 1, Alt: 1, AltGraph: 1, Meta: 1, OS: 1, CapsLock: 1, NumLock: 1,
                         ScrollLock: 1, Dead: 1, Process: 1, Compose: 1, Unidentified: 1 };
    // The button's words, the same as on Windows (windows/controller/service.py
    // _PUSH_WIT) and on the Mac (agent_screen/mac/done_bar.rs): first where
    // the user is, then the way back, and after that a witty line of the
    // agent's, in an order of each visit's own, with the way back again after
    // every three of them. A line stays HANDS_LINE_TIME, then the next comes
    // up from below while it leaves upward (HANDS_SLIDE_TIME, live_view.css).
    var HANDS_OPENING = 'You are inside the Agent screen', HANDS_WAY_BACK = 'Click when done';
    var HANDS_LINE_TIME = 4000, HANDS_SLIDE_TIME = 700;
    var HANDS_WIT = [
        'You are the boss', 'I serve you, sir', 'When will you give it back to me?', 'Click me when you are done',
        'One click and I am back at work', "Done? Click me. I'm ready.", 'Finished? Give me a click.',
        "I'm the way back. Click me.", 'Click me and I take it from here', 'Your exit is this button',
        'Tap out here when you are done', 'Click = I get my job back', 'Hand it back with one click',
        'Miss your own screen? Click.', 'This button takes you home', 'Click me. I promise to behave.',
        "All done? I'm one click away.", 'Press me when the deed is done', 'Click and the robot resumes',
        'Your screen is one click away', 'Click to return my keyboard', "Click me, I'll take the wheel",
        'Ready when you are. Click.', 'Wrap it up, then click me', 'Click to release the human',
        'End of your shift? Click here.', "Click here. I've got the rest.", 'Give me the nod. Or a click.',
        'A click here ends my break', 'Click once. No password needed.', 'Click me before I get rusty',
        'Tag me back in. Click here.', 'Visiting hours: until you click', "Take your time. I'm on the clock.",
        'Watching and learning, boss', "So that's how humans do it", 'I could never click like that',
        'Nice mouse work. Very organic.', "I'm not peeking. Much.", 'My turn soon? No pressure.',
        'Waiting patiently. Mostly.', 'You type. I take notes.', 'Human at work. Do not disturb.',
        "I'll just sit here. Quietly.", 'Is it my turn yet?', 'Wow. Real fingers. Fancy.',
        'This is your screen now. Enjoy.', 'I warmed the screen up for you', "No rush. I don't get tired.",
        'You do the hard part. Classic.', 'Me: 0 clicks. You: all of them.', 'I had it. Almost. Sort of.',
        'Thanks for the rescue, boss', 'Even robots need a hand', 'Teamwork: you work, I watch',
        "Promise I won't touch anything", 'Your wish is my command line', 'Standing by, chief',
        'Be gentle with my desktop', "I'm stretching my circuits", 'This part needed a human touch',
        "You're doing great. I think.", 'Behold: a human in the loop', 'You said Yes. No take-backs.',
        'Coffee break for me, then', "I'll remember this kindness", "Go on, show me how it's done",
        'I was this close. Honest.', 'You have the wheel, captain', 'At your service, as always',
        'Plot twist: the human helps', 'My hero has arrived', "Don't mind me. Just a button.",
        'Living my best button life', 'Shh. A master is working.', 'Standing ovation, sitting button',
        "No hands. That's why you're here.", 'The floor is yours, boss', 'I kept your seat warm',
        'Idle hands? I have none.', "You're faster than my scan", 'Was that a double click? Bold.',
        'Respect. That was a clean click.', 'Boss mode: on', 'Under new management: you', 'My screen is your screen',
        'Make yourself at home', "You steer. I'll admire.", 'No pressure. Okay, a little.', 'Loading patience... 100%',
        "I don't sigh. But if I could...", 'Screen sharing, the hard way', 'Honored to be your button',
        'This button is always on top', 'Waiting is my second best skill', 'You have the mouse. I have hope.',
        'Tell no one I needed help', 'Our little secret, boss', 'Welcome to my side of the PC',
        'Your move, grandmaster'
    ];
    var handsBox = null, handsStage = null, handsFilm = null, handsKeys = null, handsBtn = null, handsOn = false;
    var handsWords = {};                          // the button's lines: each one's words in the button, by its text
    var handsLines = [], handsLineAt = 0;         // this visit's lines in their order, and the one on show
    var handsShown = null, handsGone = null, handsLineTimer = null;
    var handsQueue = [], handsSending = false;    // what they did that has not gone out yet
    var handsDown = {};                           // the mouse buttons they hold down
    var handsAt = [0, 0];                         // the point of the picture their pointer was at last
    var handsWheel = { right: 0, down: 0, at: 0 };
    var handsAsked = 0, handsTimer = null;        // the size the film was asked in

    // The keys held with a press, by the names the backend has for them.
    function handsHeld(e) {
        var held = [];
        if (e.ctrlKey) held.push('ctrl');
        if (e.shiftKey) held.push('shift');
        if (e.altKey) held.push('alt');
        return held;
    }

    // The point of the picture under the pointer: shares of its width and height.
    function handsPoint(e) {
        var box = handsFilm.getBoundingClientRect();
        if (box.width > 0 && box.height > 0) {
            handsAt = [Math.round(Math.min(1, Math.max(0, (e.clientX - box.left) / box.width)) * 1e5) / 1e5,
                       Math.round(Math.min(1, Math.max(0, (e.clientY - box.top) / box.height)) * 1e5) / 1e5];
        }
        return handsAt;
    }

    // One request at a time, so everything arrives in the order it was done.
    // A move that has not gone out yet gives way to the next one.
    function handsFlush() {
        if (handsSending || !handsQueue.length || !window.fetch) return;
        handsSending = true;
        var batch = handsQueue;
        handsQueue = [];
        var next = function () {
            handsSending = false;
            if (handsOn) handsFlush(); else handsQueue = [];
        };
        fetch(HANDS, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ events: batch })
        }).then(next, next);
    }
    function handsSend(event) {
        if (!handsOn) return;
        var last = handsQueue[handsQueue.length - 1];
        if (event[0] === 'move' && last && last[0] === 'move') handsQueue[handsQueue.length - 1] = event;
        else handsQueue.push(event);
        handsFlush();
    }

    function handsPress(e) {
        if (!handsOn || e.button > 2 || handsDown[e.button]) return;
        e.preventDefault();                       // no text of the page is marked, and nothing is dragged
        handsKeys.focus();
        handsDown[e.button] = true;
        var at = handsPoint(e);
        handsSend(['down', at[0], at[1], e.button, handsHeld(e)]);
    }
    function handsRelease(e) {
        if (!handsOn || !handsDown[e.button]) return;
        delete handsDown[e.button];
        var at = handsPoint(e);
        handsSend(['up', at[0], at[1], e.button]);
    }
    // Over the picture, or anywhere while a button is held (a drag goes on outside it).
    function handsMove(e) {
        if (!handsOn || (e.target !== handsFilm && !Object.keys(handsDown).length)) return;
        var at = handsPoint(e);
        handsSend(['move', at[0], at[1]]);
    }
    // The window lost the keyboard and the mouse: what they held comes up.
    function handsLetGo() {
        Object.keys(handsDown).forEach(function (button) {
            handsSend(['up', handsAt[0], handsAt[1], Number(button)]);
        });
        handsDown = {};
    }

    // The wheel, in whole notches: what is left of a turn is kept for the
    // rest of it. One notch of a mouse's wheel is 120 of the page's own count
    // (wheelDelta), however far the system scrolls for it; a touchpad sends
    // parts of a notch. With Shift the page has turned the wheel sideways
    // itself; it is turned back, and the app there does with Shift what it does.
    function handsWhole(turn) { return Math.trunc(turn + (turn < 0 ? -1e-6 : 1e-6)); }
    function handsTurn(e) {
        if (!handsOn) return;
        e.preventDefault();
        var unit = e.deltaMode === 1 ? 40 : (e.deltaMode === 2 ? 800 : 1);
        var right = typeof e.wheelDeltaX === 'number' ? -e.wheelDeltaX / 120 : e.deltaX * unit / 100;
        var down = typeof e.wheelDeltaY === 'number' ? -e.wheelDeltaY / 120 : e.deltaY * unit / 100;
        var now = Date.now();
        if (e.shiftKey && !down) { down = right; right = 0; }
        if (now - handsWheel.at > 400) handsWheel.right = handsWheel.down = 0;
        handsWheel.at = now;
        handsWheel.right += right;
        handsWheel.down += down;
        right = handsWhole(handsWheel.right);
        down = handsWhole(handsWheel.down);
        if (!right && !down) return;
        handsWheel.right -= right;
        handsWheel.down -= down;
        var at = handsPoint(e);
        handsSend(['wheel', at[0], at[1], right, down, handsHeld(e)]);
    }

    // Their keys: every one goes to the Agent screen, and none to the page
    // under it. A key that writes a character is left to the text box nobody
    // sees (handsKeys), and what it wrote is sent from there (handsWrote): so
    // a character their keyboard puts together from two keys (a dead key), or
    // an input method writes, arrives whole. A key that writes nothing
    // (Enter, an arrow, F5), and any key with Ctrl or Alt, is sent as that key.
    function handsKey(e) {
        if (!handsOn) return;
        e.stopPropagation();
        if (e.ctrlKey && e.altKey && e.key === 'Backspace') {
            e.preventDefault();
            if (!e.repeat) handsDone();
            return;
        }
        if (document.activeElement !== handsKeys) handsKeys.focus();
        // Ctrl+V: left to the page, whose paste brings their clipboard's text (handsPaste).
        if (e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey && e.code === 'KeyV') return;
        if (e.isComposing || e.keyCode === 229 || e.metaKey || HANDS_PASSED[e.key]) return;
        if (e.key.length === 1 && !e.ctrlKey && !e.altKey) return;      // it writes: handsWrote sends it
        e.preventDefault();
        handsSend(['key', e.key, e.code || '', handsHeld(e)]);
    }
    // What their keys wrote into handsKeys. A character that is still being
    // put together waits until it is whole.
    function handsWrote(e) {
        if (!handsOn || (e.type === 'input' && e.isComposing)) return;
        var text = handsKeys.value;
        handsKeys.value = '';
        if (text) handsSend(['type', text]);
    }
    function handsKeyUp(e) {
        if (!handsOn) return;
        e.stopPropagation();
        e.preventDefault();
    }
    function handsPaste(e) {
        if (!handsOn) return;
        e.stopPropagation();
        e.preventDefault();
        var text = '';
        try { text = (e.clipboardData && e.clipboardData.getData('text/plain')) || ''; } catch (err) { /* none */ }
        if (text) handsSend(['text', text]);
        else handsSend(['key', 'v', 'KeyV', ['ctrl']]);       // no text of theirs: the Agent screen's own clipboard
    }

    // This visit's lines, in their order.
    function handsVisit() {
        var wit = HANDS_WIT.slice(), lines = [HANDS_OPENING, HANDS_WAY_BACK], i, j, held;
        for (i = wit.length - 1; i > 0; i--) {                // shuffled
            j = Math.floor(Math.random() * (i + 1));
            held = wit[i];
            wit[i] = wit[j];
            wit[j] = held;
        }
        for (i = 0; i < wit.length; i += 3) lines = lines.concat(wit.slice(i, i + 3), HANDS_WAY_BACK);
        return lines;
    }
    // The button shows the line that is on now: it comes up from below while
    // the one before it leaves upward. The visit's first line is just there.
    function handsLine(first) {
        if (handsGone) handsGone.className = 'live-hands-line';
        handsGone = first ? null : handsShown;
        if (handsGone) handsGone.className = 'live-hands-line t-shimmer is-off';
        handsShown = handsWords[handsLines[handsLineAt]];
        handsShown.className = 'live-hands-line t-shimmer is-on' + (first ? ' is-first' : '');
    }
    function handsNextLine() {
        handsLineAt = (handsLineAt + 1) % handsLines.length;
        handsLine(false);
        handsLineTimer = setTimeout(handsNextLine, HANDS_LINE_TIME);
    }

    function handsDone() {
        if (!handsOn || handsBtn.disabled) return;
        handsBtn.disabled = true;
        fetch(ANSWER, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ pick: 1, text: 'Done' })
        }).catch(function (err) {
            console.error('Error sending Done:', err);
            handsBtn.disabled = false;
        });
    }

    // The picture as big as fits the page, and its film asked that big: again
    // when the page got bigger (the window went full screen), or it would be soft.
    function handsFit() {
        if (!handsOn) return;
        var wide = handsStage.clientWidth, high = handsStage.clientHeight;
        var from = handsFilm.naturalWidth && handsFilm.naturalHeight ? handsFilm : shot;
        var ratio = from.naturalWidth && from.naturalHeight ? from.naturalWidth / from.naturalHeight : 16 / 9;
        var width = Math.max(1, Math.min(wide, high * ratio));
        handsFilm.style.width = width + 'px';
        handsFilm.style.height = (width / ratio) + 'px';
        var need = Math.ceil(Math.max(width, width / ratio) * (window.devicePixelRatio || 1));
        if (!handsAsked || need > handsAsked * 1.1) {
            handsAsked = need;
            handsFilm.src = FILM + '?edge=' + need + '&t=' + Date.now();
        }
    }
    function handsSize() {
        clearTimeout(handsTimer);
        handsTimer = setTimeout(handsFit, 150);
    }

    // The picture in the middle of all the room above, the button in a strip
    // of its own under it, so that it covers nothing of the Agent screen (no
    // window can be moved out from under it there). The glow lies over the
    // picture and under the button.
    function handsBuild() {
        handsBox = document.createElement('div');
        handsBox.className = 'live-hands';
        handsStage = document.createElement('div');
        handsStage.className = 'live-hands-stage';
        handsFilm = document.createElement('img');
        handsFilm.className = 'live-hands-film';
        handsFilm.alt = '';
        handsFilm.draggable = false;
        handsKeys = document.createElement('textarea');
        handsKeys.className = 'live-hands-keys';
        handsKeys.tabIndex = -1;
        handsKeys.spellcheck = false;
        handsKeys.setAttribute('autocomplete', 'off');
        handsKeys.setAttribute('autocorrect', 'off');
        handsKeys.setAttribute('autocapitalize', 'off');
        handsKeys.setAttribute('aria-label', 'Agent screen');
        var glow = document.createElement('div');
        glow.className = 'live-hands-glow';
        var bar = document.createElement('div');
        bar.className = 'live-hands-bar';
        handsBtn = document.createElement('button');
        handsBtn.type = 'button';
        handsBtn.className = 'live-hands-done';
        handsBtn.setAttribute('aria-label', HANDS_WAY_BACK);
        // Every line lies in the button, in one place: it is as wide as its longest line needs.
        [HANDS_OPENING, HANDS_WAY_BACK].concat(HANDS_WIT).forEach(function (text) {
            var line = document.createElement('span');
            line.className = 'live-hands-line';
            line.textContent = text;
            line.setAttribute('data-text', text);             // the shimmer's band is a copy of the text
            handsBtn.appendChild(line);
            handsWords[text] = line;
        });
        handsStage.appendChild(handsFilm);
        bar.appendChild(handsBtn);
        handsBox.appendChild(handsStage);
        handsBox.appendChild(glow);
        handsBox.appendChild(bar);
        handsBox.appendChild(handsKeys);
        handsFilm.addEventListener('mousedown', handsPress);
        handsFilm.addEventListener('wheel', handsTurn, { passive: false });
        handsFilm.addEventListener('contextmenu', function (e) { e.preventDefault(); });
        handsFilm.addEventListener('dragstart', function (e) { e.preventDefault(); });
        handsFilm.addEventListener('load', handsFit);              // its first picture says its shape
        handsKeys.addEventListener('input', handsWrote);
        handsKeys.addEventListener('compositionend', handsWrote);
        // A click beside the picture, or on the button: the keyboard stays with the text box.
        handsBox.addEventListener('mousedown', function (e) { e.preventDefault(); handsKeys.focus(); });
        handsBtn.addEventListener('click', handsDone);
    }

    window.screenHands = function (on) {
        if (!on) {
            if (!handsOn) return;
            handsOn = false;
            handsQueue = [];
            handsDown = {};
            clearTimeout(handsTimer);
            clearTimeout(handsLineTimer);
            document.removeEventListener('keydown', handsKey, true);
            document.removeEventListener('keyup', handsKeyUp, true);
            document.removeEventListener('paste', handsPaste, true);
            window.removeEventListener('mousemove', handsMove, true);
            window.removeEventListener('mouseup', handsRelease, true);
            window.removeEventListener('blur', handsLetGo);
            window.removeEventListener('resize', handsSize);
            handsFilm.removeAttribute('src');     // ends the request: the backend stops sending
            if (handsBox.parentNode) handsBox.parentNode.removeChild(handsBox);
            if (isOpen) startFilm();              // the open box's own film goes on
            return;
        }
        if (handsOn) return;
        if (!handsBox) handsBuild();
        handsOn = true;
        handsAsked = 0;
        handsWheel.right = handsWheel.down = 0;
        handsBtn.disabled = false;
        handsKeys.value = '';
        if (handsShown) handsShown.className = 'live-hands-line';
        if (handsGone) handsGone.className = 'live-hands-line';
        handsShown = handsGone = null;
        handsLines = handsVisit();
        handsLineAt = 0;
        handsLine(true);
        // A line comes half its slide early, as on Windows: it is in its place when its time begins.
        handsLineTimer = setTimeout(handsNextLine, HANDS_LINE_TIME - HANDS_SLIDE_TIME / 2);
        // A question still up in the strip slides away, as for the Mac's Done.
        var strip = byId('agentResponseStrip');
        if (strip && strip.classList.contains('asking') && window.hideUserChoice) window.hideUserChoice();
        if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
        document.body.appendChild(handsBox);
        handsKeys.focus();
        if (isOpen) stopFilm();                   // the open box is under it: one film is enough
        document.addEventListener('keydown', handsKey, true);
        document.addEventListener('keyup', handsKeyUp, true);
        document.addEventListener('paste', handsPaste, true);
        window.addEventListener('mousemove', handsMove, true);
        window.addEventListener('mouseup', handsRelease, true);
        window.addEventListener('blur', handsLetGo);
        window.addEventListener('resize', handsSize);
        handsFit();
    };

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
