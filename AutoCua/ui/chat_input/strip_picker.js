// The picker in the strip above the chat box (chat_input.tsx: #pickMenu in
// #agentResponseStrip). Two rows, of which the strip shows the one that is on,
// with the caret of the model and mode pickers. A click turns the caret over
// and the whole strip comes up a little: the other row stands with it, one
// under the other, the tick on the one that is on. Picking one brings the
// strip back down. So does a click elsewhere, or Esc. It holds still while a
// run goes. Up and down take the strip's one speed (chat_input.css
// --strip-speed), as all of the strip does.
//
// Which two rows, by the mode (the strip's data-group):
//   - Coder: Auto / Manual, who types in the terminal. agent_mode.js keeps
//     that and is its one writer: a pick asks it ('shellinput:set'), and the
//     picker shows what the composer's data-shell-input says.
//   - Computer use: Agent screen / Full control, where the agent works.
//     Agent screen is a desktop of its own, so your mouse,
//     keyboard and screen stay yours. Full control, the default, is your own
//     screen, as it always was. It is kept here; window.agentControl() gives
//     it ('agent_screen' or 'full'), and a change fires 'agentcontrol:changed'.
//   - Browser: Headful (the default, Chrome in a window) / Headless (Chrome
//     with no window). window.agentHeadless() gives true for Headless.
//   - Mobile use: Real device (the default, the paired phone) / Simulation
//     (one iOS Simulator or Android emulator). window.agentDevice() gives
//     'hardware' or 'simulation', and a change fires 'agentdevice:changed'.
(function () {
    'use strict';

    var control = 'full', browser = 'headful', phone = 'hardware';

    // Linux has no Agent screen yet (the app refuses one there, ui/service.py):
    // its row is grey, says (Coming soon) in place of (Beta), and is never picked.
    function soon(value) {
        return value === 'agent_screen' && document.documentElement.dataset.host === 'linux';
    }

    window.agentControl = function () { return control; };
    // A reopened chat asking again an approval of the Agent screen
    // (chat_input.js chatAskSaved): its answer goes on there.
    window.agentControlSet = function (value) {
        var next = value === 'agent_screen' ? 'agent_screen' : 'full';
        if (next === control || soon(next)) return;
        control = next;
        document.dispatchEvent(new CustomEvent('agentcontrol:changed', { detail: { control: control } }));
        paint();
    };
    window.agentHeadless = function () { return browser === 'headless'; };
    window.agentDevice = function () { return phone; };

    function strip() { return document.getElementById('agentResponseStrip'); }
    function composer() { return document.querySelector('.input-area-wrapper'); }

    // The pair the strip shows now, and the side that is on in a pair.
    function group() {
        var box = composer();
        var mode = box && box.dataset.agentMode;
        return mode === 'coder' ? 'input'
            : mode === 'browser' ? 'browser'
            : mode === 'mobile' ? 'phone'
            : 'control';
    }
    function side(pair) {
        if (pair === 'browser') return browser;
        if (pair === 'phone') return phone;
        if (pair !== 'input') return control;
        var box = composer();
        return box && box.dataset.shellInput === 'manual' ? 'manual' : 'auto';
    }

    // The strip, up with both rows in it, or as it stands.
    function open(yes) {
        var bar = strip();
        if (!bar) return;
        bar.classList.toggle('open', yes);
        var rows = bar.querySelector('.pick-options');
        if (rows) rows.setAttribute('aria-expanded', yes ? 'true' : 'false');
    }

    function paint() {
        var bar = strip();
        if (!bar) return;
        var pair = group();
        if (bar.dataset.group !== pair) open(false);     // another mode's pair: as it stands
        bar.dataset.group = pair;
        bar.dataset.control = control;
        Array.prototype.forEach.call(bar.querySelectorAll('.pick-option'), function (row) {
            var on = row.dataset.value === side(row.dataset.group);
            row.classList.toggle('selected', on);
            row.setAttribute('aria-checked', on ? 'true' : 'false');
            if (soon(row.dataset.value)) {
                row.classList.add('pick-soon');
                row.setAttribute('aria-disabled', 'true');
                var tag = row.querySelector('.pick-beta');
                if (tag) tag.textContent = '(Coming soon)';
            }
        });
    }

    function running() {
        var box = document.querySelector('.chat-input');
        return !!(box && box.classList.contains('agent-active'));
    }

    // A row picked in the open strip.
    function pick(row) {
        if (row.dataset.group === 'input') {
            var box = document.querySelector('.chat-input');
            document.dispatchEvent(new CustomEvent('shellinput:set', { detail: { mode: row.dataset.value } }));
            // Auto hands the chat box back. Manual, also when it was on already:
            // the terminal's prompt takes the focus from this row (cli_stage.js
            // answers the event).
            if (side('input') === 'auto') { if (box && !box.disabled) box.focus(); }
            else document.dispatchEvent(new CustomEvent('shellinput:changed', { detail: { mode: 'manual' } }));
        } else if (row.dataset.group === 'browser') {
            browser = row.dataset.value;
        } else if (row.dataset.group === 'phone') {
            if (row.dataset.value !== phone) {
                phone = row.dataset.value;
                // the iOS / Android pick connects again, the new way (ios_session.js, android_session.js)
                document.dispatchEvent(new CustomEvent('agentdevice:changed', { detail: { device: phone } }));
            }
        } else if (row.dataset.value !== control) {
            control = row.dataset.value;
            document.dispatchEvent(new CustomEvent('agentcontrol:changed', { detail: { control: control } }));
        }
        paint();
        // its mark springs once (chat_input.css), at the strip's one speed
        // (--strip-speed there; popup.tsx reads it: stripSpeed), and a moment
        // after that the mark is as it was
        row.classList.remove('picked');
        void row.offsetWidth;
        row.classList.add('picked');
        setTimeout(function () { row.classList.remove('picked'); }, (window.stripSpeed ? window.stripSpeed() : 0) + 50);
    }

    function wire() {
        var bar = strip();
        if (!bar) return;
        Array.prototype.forEach.call(bar.querySelectorAll('.pick-option'), function (row) {
            row.addEventListener('click', function () {
                if (running()) return;
                if (!bar.classList.contains('open')) { open(true); return; }   // the one row on show: up it comes
                if (soon(row.dataset.value)) return;                             // grey: nothing to pick yet
                pick(row);
                open(false);
            });
        });
        document.addEventListener('click', function (e) {
            if (!bar.contains(e.target)) open(false);
        });
        document.addEventListener('keydown', function (e) {
            if (e.key === 'Escape') open(false);
        });
        // The mode and Coder's Auto / Manual are agent_mode.js's, mirrored on the
        // composer: the picker follows them.
        var box = composer();
        if (box) {
            new MutationObserver(paint).observe(box, {
                attributes: true, attributeFilter: ['data-agent-mode', 'data-shell-input']
            });
        }
        // A run that starts brings it down: the picker holds still till the run ends.
        var input = document.querySelector('.chat-input');
        if (input) {
            new MutationObserver(function () {
                if (running()) open(false);
            }).observe(input, { attributes: true, attributeFilter: ['class'] });
        }
        paint();
    }

    // The strip is in the page from the start (chat_input.tsx); chat_input.js
    // fires this once it has wired the box.
    document.addEventListener('chatinput:ready', wire);
})();
