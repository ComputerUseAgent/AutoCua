// The two inline scripts of the desktop app's stop orb (AutoCua/ui/chat_input/
// pc_button.html): an extension page may not run inline scripts. Unchanged but for one
// fix: a show cancels a vanish still under way (the panel can lock again within its
// 600 ms, and the vanish's end would take the orb away for that whole task).

// The Linux app is WebKitGTK: flag it before first paint for the
// html.linux rules (macOS and Windows keep the original look).
if (navigator.userAgent.includes('Linux')) document.documentElement.classList.add('linux');

// Phase-lock the orb's animations to the wall clock (see :root in the page):
// a negative delay starts each one at the point of its cycle the clock
// says it should be at, so every copy of this page is in step. Again at a
// show: the orb's animations are off while it is hidden.
function syncClock() {
    const now = Date.now();
    const root = document.documentElement.style;
    root.setProperty('--sync-4200', -(now % 4200) + 'ms');
    root.setProperty('--sync-2500', -(now % 2500) + 'ms');
    root.setProperty('--sync-4000', -(now % 4000) + 'ms');
}
syncClock();

document.addEventListener('DOMContentLoaded', () => {
    const stopBtn = document.getElementById('stopAgentBtn');

    // window.parent === window means the file was opened directly (not embedded) -> preview mode.
    // The panel loads it in a frame: then it is embedded and its click stops the agent.
    const params = new URLSearchParams(location.search);
    const standalone = window.parent === window;

    // ?zoom=N: lay the orb out N times bigger INSIDE the page, for a host
    // that wants a big orb.
    const _zoom = parseFloat(params.get('zoom') || '');
    if (_zoom > 0) document.querySelector('.button-host').style.zoom = String(_zoom);

    if (standalone) {
        if (!(_zoom > 0)) document.body.classList.add('preview'); // big zoom
        stopBtn.classList.add('active');                          // show it so the preview isn't blank
    }

    // Expand a little, then completely vanish (and reset so it can show again later).
    let vanishTimer = 0;
    function vanish() {
        if (!stopBtn.classList.contains('active')) return;
        if (stopBtn.classList.contains('pop-vanish')) return;
        stopBtn.classList.add('pop-vanish');
        vanishTimer = setTimeout(() => {
            stopBtn.classList.remove('active', 'pop-vanish');
            // In preview mode, automatically bring the orb back after a brief pause
            // so you can test the click animation repeatedly.
            if (standalone) {
                setTimeout(() => {
                    syncClock();
                    stopBtn.classList.add('active');
                }, 800);
            }
        }, 600);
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
            // A hidden orb's animations start again now: in step with the clock.
            // One still vanishing never stopped moving: its clock stays.
            if (!stopBtn.classList.contains('active')) syncClock();
            stopBtn.classList.remove('pop-vanish');
            stopBtn.classList.add('active');
        } else if (e.data === 'pcbtn:vanish') {
            vanish();
        } else if (e.data === 'pcbtn:hide') {
            stopBtn.classList.remove('active', 'pop-vanish');
        }
    });
});
