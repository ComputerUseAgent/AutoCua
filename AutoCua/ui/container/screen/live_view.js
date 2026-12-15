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
//   window.screenTake(on, ms) take_screen on Windows' Agent screen (ui/service.py
//                           ask_in_page): the user said Yes (ms: Windows'
//                           double-click time). The screen box
//                           grows to fill the main frame, over the chat, as big
//                           as the screen's shape lets it, and it is theirs: a
//                           click on it is a click on the Agent screen, at the
//                           same place (two quick ones a double click, the
//                           right button a right click), and what they type
//                           goes there (/api/agent_screen/take). Done, in the
//                           middle of "Agent running…" above the chat box,
//                           answers the question. false: it is over, the
//                           screen goes back into the box.
// =====================================================================
(function () {
    'use strict';

    var FILM = '/api/agent_screen/live';
    var OPENED = '/api/agent_screen/opened';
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

    // take_screen (screenTake). DOUBLE: how long a click waits for a second
    // one, to go out as one double click: Windows' own double-click time,
    // the user's mouse setting, which screenTake brings (500 ms when it does
    // not). A classic window (Explorer, an
    // Open dialog) knows a double click only by its own message, which two
    // clicks sent apart never make: a shorter wait opened nothing there.
    // EXT: the keys a Windows key message marks as extended (the arrows and
    // the six keys above them, the number pad's Enter and /, the Menu key),
    // by their place on the keyboard.
    var TAKE = '/api/agent_screen/take', ANSWER = '/api/user-answer', DOUBLE = 500;
    var EXT = /^(Arrow|Page|Home$|End$|Insert$|Delete$|NumpadEnter$|NumpadDivide$|ContextMenu$)/;
    var taking = false, ending = false, takes = 0;
    var stage = null, stageBack = null, stageScreen = null, stageShot = null, stageFilm = null, doneBtn = null;
    var stageMoves = [], takeAsked = 0, takeFilmTimer = null, takeSizeTimer = null;
    var acts = [], acting = null, single = null, pressed = null, dragging = false, dead = null, deadDown = false;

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

    // Not under a take, where Tab can still reach LIVE: one film is enough.
    function show() {
        if (taking || isOpen || !turn.classList.contains('agent-screen-live') || !turn.classList.contains('agent-screen-shot')) return;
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
    // size; not under a take, where Tab can still reach Collapse: the take
    // goes on till Done. Anything else: the run is over or the box was
    // cleared, at once, and a take ends with it.
    function hide(how) {
        if (how === 'back' && taking) return;
        takeOff();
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

    // ---- take_screen: the Agent screen fills the main frame till Done ----

    // The stage, made on the first take, in the main frame over the chat
    // (live_view.css): the white behind and the screen (the turn's last
    // picture, then the film over it). Done is made with it: it goes in the
    // strip's "Agent running…" row while a take is on.
    function buildStage() {
        var grid = byId('mainGrid');
        if (!grid) return false;
        stage = document.createElement('div');
        stage.className = 'live-take-stage';
        stageBack = document.createElement('div');
        stageBack.className = 'live-take-back';
        stageScreen = document.createElement('div');
        stageScreen.className = 'live-take-screen';
        stageScreen.tabIndex = 0;
        stageScreen.setAttribute('aria-label', 'The Agent screen');
        stageShot = document.createElement('img');
        stageShot.className = 'live-take-shot';
        stageShot.alt = '';
        stageFilm = document.createElement('img');
        stageFilm.className = 'live-take-film';
        stageFilm.alt = '';
        stageScreen.appendChild(stageShot);
        stageScreen.appendChild(stageFilm);
        doneBtn = document.createElement('button');
        doneBtn.type = 'button';
        doneBtn.className = 'popup-button live-done';     // Yes's look (chat_input/popup/popup.css)
        doneBtn.textContent = 'Done';
        stage.appendChild(stageBack);
        stage.appendChild(stageScreen);
        grid.appendChild(stage);
        stage.addEventListener('mousedown', takeDown);
        stage.addEventListener('wheel', takeWheel, { passive: false });
        stageScreen.addEventListener('click', takeClick);
        stageScreen.addEventListener('contextmenu', takeRight);
        stageScreen.addEventListener('keydown', takeKey);
        stageScreen.addEventListener('keypress', takeChar);
        // The keys gone elsewhere: a dead key pressed here is used up there.
        stageScreen.addEventListener('blur', function () { dead = null; });
        window.addEventListener('mousemove', takeMove);
        window.addEventListener('mouseup', takeLetGo);
        doneBtn.addEventListener('click', takeDone);
        // The window made bigger: the film is asked again, that big.
        if (window.ResizeObserver) {
            new ResizeObserver(function () {
                clearTimeout(takeSizeTimer);
                takeSizeTimer = setTimeout(function () {
                    var edge = Math.max(stageScreen.offsetWidth, stageScreen.offsetHeight) * (window.devicePixelRatio || 1);
                    if (taking && stage.classList.contains('has-film') && edge > takeAsked * 1.1) takeFilm();
                }, 300);
            }).observe(stageScreen);
        }
        return true;
    }

    // The film on the stage, as many pixels as the screen's longer side
    // shows. Its first picture in, it shows over the turn's last one, and the
    // screen takes its shape.
    function takeFilm() {
        takeAsked = Math.ceil(Math.max(stageScreen.offsetWidth, stageScreen.offsetHeight) * (window.devicePixelRatio || 1));
        stageFilm.onload = takeFilmIn;
        stageFilm.onerror = function () { stage.classList.remove('has-film'); };
        stageFilm.src = FILM + '?edge=' + takeAsked + '&t=' + Date.now();
        clearInterval(takeFilmTimer);
        takeFilmTimer = setInterval(takeFilmIn, 150);      // a film's pictures do not each fire `load`
    }
    function takeFilmIn() {
        if (!stageFilm.naturalWidth || !stageFilm.naturalHeight) return;
        clearInterval(takeFilmTimer);
        takeFilmTimer = null;
        stage.style.setProperty('--take-ar', String(stageFilm.naturalWidth / stageFilm.naturalHeight));
        stage.classList.add('has-film');
    }

    // The point of the Agent screen under the pointer, as shares of its
    // picture (0 to 1), or null off it: the picture fills the stage's screen.
    // `edge`: off it, the nearest point on its edge (a drag that went out).
    function pointOf(e, edge) {
        var r = stageScreen.getBoundingClientRect();
        if (r.width < 1 || r.height < 1) return null;
        var x = (e.clientX - r.left) / r.width, y = (e.clientY - r.top) / r.height;
        if (edge) return { x: Math.min(Math.max(x, 0), 1), y: Math.min(Math.max(y, 0), 1) };
        return x >= 0 && x <= 1 && y >= 0 && y <= 1 ? { x: x, y: y } : null;
    }

    // The user's clicks, keys, drags and wheel go out one at a time, in their
    // order: what comes while one is on its way joins the last one waiting of
    // its kind (keys, typed text, a drag's moves, the wheel the same way).
    function act(what) {
        var last = acts[acts.length - 1];
        if (last && what.text !== undefined && last.text !== undefined) last.text += what.text;
        else if (last && what.press && last.press) last.press = last.press.concat(what.press);
        else if (last && what.drag === 'move' && last.drag === 'move') last.path = last.path.concat(what.path);
        else if (last && what.wheel && last.wheel && what.across === last.across) {
            last.wheel += what.wheel;
            last.x = what.x;
            last.y = what.y;
        } else acts.push(what);
        if (!acting) acting = drain();
    }
    function drain() {
        var next = acts.shift();
        if (!next) {
            acting = null;
            return Promise.resolve();
        }
        return fetch(TAKE, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(next)
        })
            .then(function (answer) { return answer.json(); })
            .then(function (said) {
                if (said && said.status === 'error') console.warn('Not done on the Agent screen:', said.message);
            })
            .catch(function (err) { console.error('Error sending to the Agent screen:', err); })
            .then(drain);
    }

    // A click that waits for a second one goes now, as a single click.
    function flushClick() {
        var was = single;
        if (!was) return;
        clearTimeout(was.timer);
        single = null;
        act({ x: was.at.x, y: was.at.y, clicks: 1 });
    }

    // The keys come to the screen with a press on the stage, on the screen or
    // just beside it; no picture drag, no text selection.
    function takeDown(e) {
        if (!taking) return;
        e.preventDefault();
        if (dragging) dragEnd(e);
        pressed = { x: e.clientX, y: e.clientY, at: !ending && e.button === 0 && pointOf(e), dragged: false };
        // The second press of a double click: Windows counts the wait from
        // press to press, so the waiting click waits on for this one's release.
        if (single && e.button === 0 && e.detail === 2) {
            clearTimeout(single.timer);
            single.timer = setTimeout(flushClick, DOUBLE);
        }
        stageScreen.focus({ preventScroll: true });
    }
    // A press on the screen that moves over 4 px (as Windows counts a drag)
    // is a drag there: the button goes down where it was pressed, follows the
    // mouse (to the screen's edge, out of it), and comes up where it is let go.
    function takeMove(e) {
        if (!taking || ending || !pressed || !pressed.at) return;
        if (!(e.buttons & 1)) {                   // let go where this page did not see it
            if (dragging) dragEnd(e);
            pressed.at = null;
            return;
        }
        if (!dragging) {
            if (Math.abs(e.clientX - pressed.x) <= 4 && Math.abs(e.clientY - pressed.y) <= 4) return;
            dragging = pressed.dragged = true;
            flushClick();
            act({ drag: 'down', path: [[pressed.at.x, pressed.at.y]] });
        }
        var at = pointOf(e, true);
        act({ drag: 'move', path: [[at.x, at.y]] });
    }
    function takeLetGo(e) {
        if (e.button !== 0) return;
        if (pressed) pressed.at = null;           // that press is over: no drag starts from it now
        if (dragging) dragEnd(e);
    }
    function dragEnd(e) {
        dragging = false;
        var at = pointOf(e, true);
        if (taking && at) act({ drag: 'up', path: [[at.x, at.y]] });
    }
    function takeClick(e) {
        if (!taking || ending || e.button !== 0) return;
        // A drag went as a drag (takeMove), not as a click where it was let
        // go, which would press whatever is there.
        if (pressed && (pressed.dragged || Math.abs(e.clientX - pressed.x) > 4 || Math.abs(e.clientY - pressed.y) > 4)) return;
        var at = pointOf(e);
        if (!at) return;
        if (e.detail === 2 && single) {           // the second press of a double click
            clearTimeout(single.timer);
            single = null;
            act({ x: at.x, y: at.y, clicks: 2 });
            return;
        }
        if (e.detail > 2) {                       // a third press goes at once, so it is a triple click there too
            flushClick();
            act({ x: at.x, y: at.y, clicks: 1 });
            return;
        }
        flushClick();
        single = { at: at, timer: setTimeout(flushClick, DOUBLE) };
    }
    function takeRight(e) {
        if (!taking) return;
        e.preventDefault();
        // The mouse's right button only: the Menu key went as that key, and
        // its menu here (Chromium opens one on its key up) is no click.
        var at = !ending && e.button === 2 && pointOf(e);
        if (!at) return;
        flushClick();
        act({ x: at.x, y: at.y, right: true });
    }
    // A key goes there as the user pressed it: its Windows code, with Ctrl,
    // Shift, Alt, AltGr and Caps Lock as they were (Ctrl+C, Ctrl+V, Ctrl+X
    // too: the user is at the keys). One that types takes its character
    // with it, as the user's keyboard made it.
    function takeKey(e) {
        if (!taking || e.isComposing || e.metaKey) return;
        var altGr = !!(e.getModifierState && e.getModifierState('AltGraph'));   // a sign typed with AltGr comes with Ctrl and Alt
        var ctrl = e.ctrlKey && !altGr, alt = e.altKey && !altGr;
        var caps = !!(e.getModifierState && e.getModifierState('CapsLock'));
        // A dead key (` ´ ^ ¨ on many layouts) makes nothing yet: Windows
        // makes its sign, or a letter with it, at the next key that types,
        // and keeps it waiting past an arrow, an F-key, Ctrl or Alt with a key.
        deadDown = e.key === 'Dead';
        if (deadDown) {
            dead = { vk: e.keyCode, shift: e.shiftKey, altgr: altGr, caps: caps };
            return;
        }
        if (ending) return;
        // A held key: one more press waits at most, so nothing goes on after
        // it is let go (each press there takes longer than a repeat here).
        if (e.repeat && acts.length) {
            e.preventDefault();
            e.stopPropagation();
            return;
        }
        var vk = e.keyCode;
        // Shift, Ctrl, Alt, the Windows keys and the locks alone, and an
        // input method's own key, are pressed nowhere there.
        if (!vk || vk === 229 || (vk >= 16 && vk <= 18) || vk === 20 || vk === 91 || vk === 92 || vk === 144 || vk === 145) return;
        var types = Array.from(e.key).length === 1 && !ctrl && !alt;
        // After a dead key, a key that types: what Windows made of the two
        // comes as keypress (takeChar).
        if (dead && types) {
            dead = null;
            return;
        }
        var press = { vk: vk, ext: EXT.test(e.code), ctrl: ctrl, shift: e.shiftKey, alt: alt, altgr: altGr, caps: caps,
                      name: [ctrl && 'Ctrl', alt && 'Alt', e.key].filter(Boolean).join('+') };
        if (types) press.text = e.key;
        // Enter, Tab, Backspace or Escape after a dead key: its sign first, as
        // Windows types it (the backend reads it from the user's layout).
        if (dead && !ctrl && !alt && (vk === 13 || vk === 9 || vk === 8 || vk === 27)) {
            press.dead = dead;
            dead = null;
        }
        e.preventDefault();
        e.stopPropagation();
        flushClick();
        act({ press: [press] });
    }
    // What a dead key and the key after it made (takeKey). Every other key
    // down here is cancelled, so it makes no keypress.
    function takeChar(e) {
        if (!taking || ending || Array.from(e.key).length !== 1) return;
        e.preventDefault();
        if (deadDown) dead = null;                // a second dead key: Windows typed both signs, nothing waits
        flushClick();
        act({ text: e.key });
    }
    // The wheel turns there, where the mouse is, in Windows' steps (120 a
    // notch, up or right more); the chat under the stage stays as it is.
    function takeWheel(e) {
        if (!taking) return;
        e.preventDefault();
        // Ctrl with the wheel, and a touchpad's pinch (it comes so), is a
        // zoom: it does nothing there. Sent, a pinch scrolled the app far
        // (18 notches for one). Ctrl+plus and Ctrl+minus zoom, as keys.
        if (e.ctrlKey) return;
        var at = !ending && pointOf(e);
        if (!at) return;
        var across = Math.abs(e.deltaX) > Math.abs(e.deltaY);
        var px = e.deltaMode === 1 ? 40 : e.deltaMode === 2 ? 800 : 1.2;      // lines or pages, else pixels
        var turn = Math.round(across ? (-e.wheelDeltaX || e.deltaX * px) : (e.wheelDeltaY || -e.deltaY * px));
        if (!turn) return;
        flushClick();
        act({ x: at.x, y: at.y, wheel: turn, across: across });
    }

    // Done: once all the user did is done there, the answer to the waiting
    // run. Sent, the take is over; not sent, Done can be pressed again. Only
    // while its own take is on: one ended meanwhile (Stop, another chat) has
    // nothing to answer, and a later question is not its own.
    function takeDone(e) {
        // Not a double click's second press: Done stands where Yes was, so a
        // double click on Yes would end the take at once.
        if (!taking || ending || (e && e.detail > 1)) return;
        ending = true;
        doneBtn.disabled = true;
        flushClick();
        var take = takes;
        var still = function () { return taking && takes === take; };
        Promise.resolve(acting)
            .then(function () {
                if (!still()) return null;
                return fetch(ANSWER, {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify({ pick: 1, text: 'Done' })
                }).then(function () { if (still()) window.screenTake(false); });
            })
            .catch(function (err) {
                console.error('Error sending Done:', err);
                if (!still()) return;
                ending = false;
                doneBtn.disabled = false;
            });
    }

    // The picture in the chat's screen box (a little inside the box on a run's
    // moving background), the stage's screen comes out of and goes back into:
    // null when it is out of the chat's view.
    function boxInView() {
        var sc = byId('chatScroll');
        var r = shot.getBoundingClientRect(), v = sc && sc.getBoundingClientRect();
        if (r.width < 2 || r.height < 2) r = frame.getBoundingClientRect();
        if (!v || r.width < 2 || r.height < 2) return null;
        return r.bottom > v.top && r.top < v.bottom && r.right > v.left && r.left < v.right ? r : null;
    }

    function endStageMoves() {
        var old = stageMoves;
        stageMoves = [];
        old.forEach(function (m) { try { m.cancel(); } catch (e) { /* over already */ } });
    }

    // The stage's screen comes out of the screen box (`from`), or goes back
    // into it (`back`), by transform alone, while the white behind it comes
    // or goes; with no box in view the whole stage fades. `then` runs once it
    // has, at once where nothing moves.
    function moveStage(from, back, then) {
        endStageMoves();
        var to = stageScreen.getBoundingClientRect();
        if (reduced() || !stage.animate || to.width < 2) {
            if (then) then();
            return;
        }
        var how = { duration: MOVE, easing: EASE, fill: back ? 'forwards' : 'none' };
        var fade = back ? [{ opacity: 1 }, { opacity: 0 }] : [{ opacity: 0 }, { opacity: 1 }];
        var mine;
        if (from) {
            var small = 'translate(' + (from.left - to.left) + 'px, ' + (from.top - to.top) + 'px) scale('
                + (from.width / to.width) + ', ' + (from.height / to.height) + ')';
            mine = [stageScreen.animate(back ? [{ transform: 'none' }, { transform: small }]
                                             : [{ transform: small }, { transform: 'none' }], how),
                    stageBack.animate(fade, how)];
        } else {
            mine = [stage.animate(fade, how)];
        }
        stageMoves = mine;
        mine[0].onfinish = function () {
            if (stageMoves !== mine) return;
            if (then) then();
        };
    }

    // The stage goes: without its src the film's request ends.
    function stageGone() {
        endStageMoves();
        clearInterval(takeFilmTimer);
        takeFilmTimer = null;
        stageFilm.onload = stageFilm.onerror = null;
        stageFilm.removeAttribute('src');
        stage.classList.remove('on', 'has-film');
    }

    // The take is over. back (Done): the screen goes back into the screen
    // box in the chat, and the big view's film, if that is open, comes back.
    // Otherwise (the run is over, the chat was cleared) the stage goes at once.
    function takeOff(back) {
        if (!taking) return;
        taking = ending = dragging = deadDown = false;
        dead = pressed = null;
        if (single) clearTimeout(single.timer);
        single = null;
        acts.length = 0;
        if (stage.contains(document.activeElement)) document.activeElement.blur();
        doneBtn.remove();
        if (!back) {
            stageGone();
            return;
        }
        // The big view's film comes back while the screen goes back onto it,
        // so that box never shows its picture from before the take.
        if (isOpen) startFilm();
        moveStage(boxInView(), true, stageGone);
    }

    window.screenTake = function (on, ms) {
        if (!on) {
            takeOff(true);
            return;
        }
        if (taking || (!stage && !buildStage())) return;
        DOUBLE = ms > 0 ? ms : 500;
        taking = true;
        ending = false;
        takes++;
        doneBtn.disabled = false;
        var from = boxInView();
        // The big view's own film rests meanwhile: one film is enough.
        if (isOpen) stopFilm();
        var src = shot.getAttribute('src');
        if (src) stageShot.src = src;
        else stageShot.removeAttribute('src');
        var ar = shot.naturalWidth && shot.naturalHeight ? shot.naturalWidth / shot.naturalHeight
            : parseFloat(getComputedStyle(turn).getPropertyValue('--screen-ar')) || 1.6;
        stage.style.setProperty('--take-ar', String(ar));
        stage.classList.remove('has-film');
        stage.classList.add('on');
        // Done in the middle of "Agent running…" above the chat box
        // (chat_input.tsx), that row shown: a question still up in the strip
        // (another chat's, saved) slides away, and the row is the run's.
        var strip = byId('agentResponseStrip');
        if (strip && strip.classList.contains('asking') && window.hideUserChoice) window.hideUserChoice();
        if (strip) strip.classList.add('active');
        ((strip && strip.querySelector('.strip-run')) || stage).appendChild(doneBtn);
        takeFilm();
        moveStage(from, false, null);
        stageScreen.focus({ preventScroll: true });
    };

    // app_exchange on the Mac's Agent screen (ui/service.py ask_in_page): an
    // app of the Agent screen is on the user's own screen, for something they
    // do in it themselves. Done, in the middle of "Agent running…" above the
    // chat box as a take's, is the answer to the waiting run, and the app
    // then goes back by itself. Not sent, Done can be pressed again.
    var exchangeBtn = null, exchanging = false;
    window.exchangeDone = function (on) {
        if (!on) {
            exchanging = false;
            if (exchangeBtn) exchangeBtn.remove();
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
        exchangeBtn.disabled = false;
        // The run's row shown, as for a take: a question still up in the strip slides away.
        var strip = byId('agentResponseStrip');
        if (strip && strip.classList.contains('asking') && window.hideUserChoice) window.hideUserChoice();
        if (strip) strip.classList.add('active');
        ((strip && strip.querySelector('.strip-run')) || strip || document.body).appendChild(exchangeBtn);
    };

    // A take holds the run on its question till Done, and so does an app that
    // is with the user: another chat leaves it waiting, as it does a question
    // still in the box (chat.js).
    var questionWaiting = window.questionWaiting;
    window.questionWaiting = function () { return taking || exchanging || !!(questionWaiting && questionWaiting()); };

    window.screenLive = function (on) {
        turn.classList.remove('agent-screen-shot');
        turn.classList.toggle('agent-screen-live', !!on);
        if (on) onShot(); else hide('end');
    };

    shot.addEventListener('load', onShot);
    btn.addEventListener('click', function () { if (isOpen) hide('back'); else show(); });
    if (collapse) collapse.addEventListener('click', function () { hide('back'); });
    if (window.ResizeObserver) new ResizeObserver(onSize).observe(zone);
    else window.addEventListener('resize', onSize);
})();
