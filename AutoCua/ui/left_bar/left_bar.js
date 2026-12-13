// Left Bar — wires the panel (left_bar.tsx, in the page from the start) once
// and reveals it; the splash overlay covers it until splashDone. Kept out of
// the monolithic script.js so the component stays self-contained in its own
// folder.
(function () {
    'use strict';

    function reveal(bar) {
        // rAF so the initial hidden state is committed before the transition.
        requestAnimationFrame(function () {
            bar.classList.add('revealed');
            var toggle = document.getElementById('leftBarToggle');
            if (toggle) toggle.classList.add('revealed');
        });
    }

    // Collapse toggle on the bar's edge: body.left-bar-collapsed shrinks the
    // bar to an icon rail (left_bar.css) and, through --left-bar-w
    // (css/style.css), moves what the bar places. The new places are laid
    // out once, at the click; then each part slides there from where it was
    // with translate alone, which the GPU does with no work for the page
    // frame by frame (owner, 2026-12-13: next to no cost). The bar keeps its
    // open width meanwhile (left-bar-animating): its edge slides while its
    // content slides back the other way, so the logo, the rail and the cog
    // stay put. Only the chat's frame (#mainGrid) changes its own width, its
    // text wrapping as it goes, so when something shows in it, it alone moves
    // its left edge frame by frame. A window resize still snaps.
    var SLIDE = { duration: 450, easing: 'cubic-bezier(0.25, 0.8, 0.25, 1)' };
    var HOLD = { duration: SLIDE.duration, easing: SLIDE.easing, fill: 'forwards' };
    // Placed by --left-bar-w by the left edge (the toggle, the mode's bot) or
    // centred right of the bar (the welcome words, the chat box, the toast):
    // either way each one's middle moves as far as it has to.
    var MOVERS = ['leftBarToggle', 'modeBot', 'welcomeHero', 'chatWrapper', 'appToast'];
    function middle(el) {
        var r = el.getBoundingClientRect();
        return r.left + r.width / 2;
    }
    function wireToggle(toggle) {
        var bar = document.getElementById('leftBar');
        var content = bar.querySelector('.left-bar-content');
        var grid = document.getElementById('mainGrid');
        var running = [];
        var current = null;
        toggle.addEventListener('click', function () {
            var body = document.body;
            // Where everything is now (mid-slide too); what is not shown stays out.
            var movers = MOVERS.map(function (id) { return document.getElementById(id); })
                .filter(function (el) {
                    return el && el.getClientRects().length && getComputedStyle(el).opacity !== '0';
                });
            var from = movers.map(middle);
            var edgeFrom = bar.getBoundingClientRect().right;
            var gridFrom = grid ? grid.getBoundingClientRect().left : 0;
            running.forEach(function (a) { a.cancel(); });
            running = [];

            body.classList.add('left-bar-animating');
            var collapsed = body.classList.toggle('left-bar-collapsed');
            var label = collapsed ? 'Expand sidebar' : 'Collapse sidebar';
            toggle.setAttribute('aria-expanded', collapsed ? 'false' : 'true');
            toggle.setAttribute('aria-label', label);
            toggle.title = label;

            // Where everything goes: laid out once, here.
            var edge = parseFloat(getComputedStyle(body).getPropertyValue('--left-bar-w'));
            var open = bar.getBoundingClientRect().width;
            var to = movers.map(middle);
            var gridTo = grid ? grid.getBoundingClientRect().left : 0;

            function go(el, keyframes, timing) {
                var a = el.animate(keyframes, timing);
                running.push(a);
                return a;
            }
            var slide = go(bar, [{ translate: (edgeFrom - open) + 'px 0px' },
                                 { translate: (edge - open) + 'px 0px' }], HOLD);
            go(content, [{ translate: (open - edgeFrom) + 'px 0px' },
                         { translate: (open - edge) + 'px 0px' }], HOLD);
            movers.forEach(function (el, i) {
                var dx = from[i] - to[i];
                if (Math.abs(dx) >= 0.5) go(el, [{ translate: dx + 'px 0px' }, { translate: '0px 0px' }], SLIDE);
            });
            // In a new chat the frame is empty (the welcome words stand in its
            // place, unless Skills covers them): it just takes its new place.
            var hero = document.getElementById('welcomeHero');
            var empty = hero && !hero.classList.contains('hidden') && !body.classList.contains('skills-open');
            if (grid && !empty && Math.abs(gridFrom - gridTo) >= 0.5) {
                go(grid, [{ left: gridFrom + 'px' }, { left: gridTo + 'px' }], SLIDE);
            }
            // At the end the bar takes its own width at its place, in the same
            // frame as its slide goes.
            current = slide;
            slide.onfinish = function () {
                if (current !== slide) return;
                running.forEach(function (a) { a.cancel(); });
                running = [];
                body.classList.remove('left-bar-animating');
            };
        });
    }

    function revealWhenReady(bar) {
        // Reveal as soon as the bar is wired — the splash overlay still covers
        // it until splashDone, so there is no extra fade lag after the animation.
        reveal(bar);
    }

    // GitHub button: opens the repo. The click POSTs /api/open-github rather
    // than using a plain <a href>, because a link would navigate the pywebview
    // window itself instead of opening the system browser; the URL is fixed
    // server-side (service.py open_github). Every copy is wired: the footer's
    // and its copy in the Settings cover (cornerCopy).
    function wireGithubLink() {
        document.querySelectorAll('.gh-link').forEach(function (link) {
            link.addEventListener('click', function () {
                fetch('/api/open-github', { method: 'POST' })
                    .catch(function () { /* non-fatal: the browser just doesn't open */ });
            });
        });
    }

    // Settings covers the whole window and hides the bar under it
    // (left_bar.css), so the bar's header stands in the cover's top corners: a
    // copy without the ids, laid out at the same spot, logo left, plus a copy
    // of the footer's GitHub button on the right.
    function cornerCopy(bar) {
        var cover = document.getElementById('settingsOverlay');
        var header = bar.querySelector('#leftBarHeader');
        if (!cover || !header || cover.querySelector('.settings-corners')) return;
        var copy = header.cloneNode(true);
        copy.removeAttribute('id');
        copy.className = 'settings-corners';
        var gh = bar.querySelector('#ghLink');
        if (gh) copy.appendChild(gh.cloneNode(true));
        copy.querySelectorAll('[id]').forEach(function (el) { el.removeAttribute('id'); });
        cover.insertBefore(copy, cover.firstChild);
    }

    // Once, a moment after DOMContentLoaded: when the bar's fetched markup
    // used to arrive, so everything keeps its order.
    var wired = false;
    function inject() {
        var bar = document.getElementById('leftBar');
        if (!bar || wired) return;
        wired = true;
        var toggle = document.getElementById('leftBarToggle');
        if (toggle) wireToggle(toggle);
        // Let dependent components (the settings button, New chat) wire up
        // their parts of the bar.
        document.dispatchEvent(new CustomEvent('leftbar:ready', { detail: { bar: bar } }));
        cornerCopy(bar);
        wireGithubLink();
        revealWhenReady(bar);
    }

    function schedule() { setTimeout(inject, 0); }
    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', schedule);
    } else {
        schedule();
    }
})();
