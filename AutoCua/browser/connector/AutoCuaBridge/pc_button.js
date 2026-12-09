// The two inline scripts of the desktop app's stop orb (AutoCua/ui/chat_input/
// pc_button.html): an extension page may not run inline scripts. Unchanged but for one
// fix: a show cancels a vanish still under way (the panel can lock again within its
// 600 ms, and the vanish's end would take the orb away for that whole task).

// The Linux app is WebKitGTK: flag it before first paint for the
// html.linux rules (macOS and Windows keep the original look).
if (navigator.userAgent.includes('Linux')) document.documentElement.classList.add('linux');

// Phase-lock the orb's animations to the wall clock (see :root in the page):
// a negative delay starts each one at the point of its cycle the clock
// says it should be at, so every copy of this page is in step.
(function () {
    const now = Date.now();
    const root = document.documentElement.style;
    root.setProperty('--sync-pulse1', -((now - 300) % 4200) + 'ms');
    root.setProperty('--sync-4200', -(now % 4200) + 'ms');
    root.setProperty('--sync-2500', -(now % 2500) + 'ms');
    root.setProperty('--sync-4000', -(now % 4000) + 'ms');
})();

document.addEventListener('DOMContentLoaded', () => {
    const stopBtn = document.getElementById('stopAgentBtn');
    // window.parent === window means the file was opened directly (not embedded) -> preview mode.
    const standalone = window.parent === window;
    // ?zoom=N: lay the orb out N times bigger INSIDE the page, for a host
    // that wants a big orb. CSS zoom, not a
    // transform and not a scaled iframe: those two enlarge an already
    // rendered 42-px picture, and WebKitGTK's compositor turns the orb's
    // blur into a jagged, bleached disc that way (measured); zoom
    // renders the filters at the big size, like the small orb, so it
    // looks the same as in any browser.
    const _zoom = parseFloat(new URLSearchParams(location.search).get('zoom') || '');
    if (_zoom > 0) document.querySelector('.button-host').style.zoom = String(_zoom);
    if (standalone) {
        document.body.classList.add('preview');  // big zoom
        stopBtn.classList.add('active');         // show it so the preview isn't blank
    }

    // Expand a little, then completely vanish (and reset so it can show again later).
    let vanishTimer = 0;
    function vanish() {
        // Only vanish something that's actually showing. Prevents a "ghost pop":
        // after a manual stop the backend also calls agentComplete -> another vanish,
        // and the pop-vanish keyframe (opacity:1 at its start) would flash the
        // already-hidden orb back into view.
        if (!stopBtn.classList.contains('active')) return;
        if (stopBtn.classList.contains('pop-vanish')) return;
        stopBtn.classList.add('pop-vanish');
        vanishTimer = setTimeout(() => stopBtn.classList.remove('active', 'pop-vanish'), 600);
    }

    // Click the orb: play the vanish, and (when embedded) tell the parent app to stop the agent.
    stopBtn.addEventListener('click', () => {
        if (stopBtn.classList.contains('pop-vanish')) return;
        vanish();
        if (!standalone) parent.postMessage('pcbtn:clicked', '*');
    });

    // Commands from the parent app.
    window.addEventListener('message', (e) => {
        if (e.data === 'pcbtn:show') {
            clearTimeout(vanishTimer);
            stopBtn.classList.remove('pop-vanish');
            stopBtn.classList.add('active');
        } else if (e.data === 'pcbtn:vanish') {
            vanish();
        } else if (e.data === 'pcbtn:hide') {
            stopBtn.classList.remove('active', 'pop-vanish');
        }
    });
});
