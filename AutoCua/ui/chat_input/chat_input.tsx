// Chat input — the bottom text box (the agent-start input), inside
// #chatWrapper (index.tsx). Holds the output / cli / agent-activated strip
// areas plus the input bar (the textarea and the send / stop orbs), with the
// agent mode picker (agent_mode/agent_mode.tsx) and the memory ring
// (memory_bar/memory_bar.tsx) in their places. This was chat_input.html,
// injected by chat_input.js; chat_input.js still wires it (Enter-to-send,
// the orbs, streaming) and fires 'chatinput:ready' for the parts' scripts.
// The two orbs stay separate pages in iframes (send_button.html,
// pc_button.html): the browser extension and the banners load them too.
import { useEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { BorderBeam } from 'border-beam';
import { WaveController, snapshot } from 'distortion-waves';
import { AgentMode } from '../agent_mode/agent_mode.tsx';
import { MemoryBar } from '../memory_bar/memory_bar.tsx';
import { MicButton, VoiceBar } from '../voice_mode/voice_mode.tsx';
import { Popup } from './popup/popup.tsx';

// The marks of the strip's picker (the strip above the chat box), drawn once
// each. Agent screen / Full control: a box (the Agent screen) and the mode picker's
// This PC monitor. Coder's Auto / Manual: a round face made of a prompt, a
// > over a smile, and the keyboard. One part of each takes a soft fill in
// its colour (chat_input.css).
const PICK_BOX = (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        <path className="pick-box-top" d="M12 3l8 4.5-8 4.5-8-4.5z" />
        <path d="M4 7.5v9l8 4.5 8-4.5v-9" /><path d="M12 12v9" />
    </svg>
);
const PICK_PC = (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        <rect className="pick-pc-screen" x="3" y="4" width="18" height="12" rx="1" />
        <path d="M7 20h10" /><path d="M9 16v4" /><path d="M15 16v4" />
    </svg>
);
const PICK_AUTO = (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        <circle className="pick-auto-face" cx="12" cy="12" r="9" />
        <path d="M10.5 7.5l3.5 2.5-3.5 2.5" /><path d="M8 14.8c2 2.6 6 2.6 8 0" />
    </svg>
);
const PICK_MANUAL = (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        <rect className="pick-keys-body" x="2" y="4" width="20" height="16" rx="2" />
        <path d="M6 8h.01" /><path d="M10 8h.01" /><path d="M14 8h.01" /><path d="M18 8h.01" />
        <path d="M8 12h.01" /><path d="M12 12h.01" /><path d="M16 12h.01" /><path d="M7 16h10" />
    </svg>
);
// Browser's Headful / Headless: a browser window, and the same window dashed
// (no window on screen). Mobile use's Real device / Simulation: a phone, and
// the same phone dashed.
const PICK_WINDOW = (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        <rect className="pick-win-body" x="3" y="4" width="18" height="16" rx="2" />
        <path d="M3 9h18" /><path d="M6.5 6.5h.01" /><path d="M9.5 6.5h.01" />
    </svg>
);
const PICK_NO_WINDOW = (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        <rect className="pick-win-ghost" x="3" y="4" width="18" height="16" rx="2" strokeDasharray="3 3" />
        <path d="M3 9h18" strokeDasharray="3 3" />
    </svg>
);
const PICK_PHONE = (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        <rect className="pick-phone-body" x="6" y="2" width="12" height="20" rx="2.5" />
        <path d="M11 18h2" />
    </svg>
);
const PICK_SIM_PHONE = (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        <rect className="pick-phone-ghost" x="6" y="2" width="12" height="20" rx="2.5" strokeDasharray="3 3" />
        <path d="M11 18h2" />
    </svg>
);
// At a row's right, in one place: the pickers' caret while the strip is
// closed, the tick on the side that is on while it is open.
const PICK_MARK = (
    <span className="pick-mark" aria-hidden="true">
        <svg className="chat-dropdown-chevron pick-chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"><path d="M18 15l-6-6-6 6" /></svg>
        <svg className="pick-tick" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round"><path d="M5 12l5 5L20 7" /></svg>
    </span>
);
// Computer use's two rows, from the top. The first is the one that is on when
// the app opens (strip_picker.js starts with the same).
const PICK_CONTROL = ['agent_screen', 'full'];

// A phone pairing, by Daisy chain (agent_mode/daisy_session.js) or by Mobile
// use's iPhone or Android (ios_session.js, android_session.js): each says
// when its pairing starts and ends ('phone:pairing', detail {who, on}). Calls
// back whether any is pairing, so one that ends as the next starts never
// turns it off.
function onPairing(cb: (on: boolean) => void): () => void {
    const who = new Set<string>();
    const hear = (e: Event) => {
        const d = (e as CustomEvent<{ who: string; on: boolean }>).detail;
        if (d.on) who.add(d.who);
        else who.delete(d.who);
        cb(who.size > 0);
    };
    document.addEventListener('phone:pairing', hear);
    return () => document.removeEventListener('phone:pairing', hear);
}

// A phone pairing (onPairing), and a sent task's run: a colourful glow
// pulses outside the chat box, the strip and the box under it as one: the
// border-beam library's pulse-outside, in its light theme for the white page
// (owner, 2026-12-14: Daisy chain's pairing glow "when it's running and also
// when it's pairing", and the same for the iPhone and Android). A run is the
// chat input's agent-active class (chat_input.js), from the moment the task
// is sent till its run ends (it also comes off while the agent waits on the
// user's answer). The library glows around its one child (the stack): it
// reads its corner and size, and draws the glow behind it. A run's is a
// little fainter than a pairing's, so the two read apart (owner, 2026-12-14:
// "a little more subtle").
const RUN_GLOW = 0.6;

function PairBeam({ children }: { children: ReactNode }) {
    const stack = useRef<HTMLDivElement>(null);
    const [pairing, setPairing] = useState(false);
    const [running, setRunning] = useState(false);
    // its strength (the library's, 0 to 1): while it fades out it keeps the one it had
    const [level, setLevel] = useState(1);
    const want = pairing ? 1 : running ? RUN_GLOW : level;
    if (want !== level) setLevel(want);
    useEffect(() => {
        const quit = onPairing(setPairing);
        const input = stack.current && stack.current.querySelector('.chat-input');
        const run = () => setRunning(!!input && input.classList.contains('agent-active'));
        run();
        const seen = new MutationObserver(run);
        if (input) seen.observe(input, { attributes: true, attributeFilter: ['class'] });
        return () => {
            quit();
            seen.disconnect();
        };
    }, []);
    return (
        <BorderBeam className="pair-beam" size="pulse-outside" colorVariant="colorful" theme="light" duration={1.96}
                    strength={want} active={pairing || running}>
            <div className="chat-box-stack" ref={stack}>{children}</div>
        </BorderBeam>
    );
}

// What the wave bends as it passes: "Made to do..." in a new chat, and
// Coder's terminal in Coder (it fills the frame, cli/cli_stage.js); with
// neither, the chat.
function underWave(): HTMLElement[] {
    const shown: HTMLElement[] = [];
    const hero = document.getElementById('welcomeHero');
    if (hero && !hero.classList.contains('hidden')) shown.push(hero);
    const term = document.body.classList.contains('cli-coder') && document.getElementById('cliContainer');
    if (term) shown.push(term);
    const chat = !shown.length && document.getElementById('chatScroll');
    if (chat) shown.push(chat);
    return shown;
}

// A phone paired ('phone:paired': Daisy chain once every phone has answered,
// the iPhone or Android once it is connected, never when it is not), or
// another mode picked: a wave (the distortion-waves library, vertical,
// colorful) comes out of the chat box and goes up over the whole window, in
// and around the main container, bending and blurring the text it passes.
// Its layer is this one invisible box, stretched side to side over the
// window (chat_input.css), rendered by index.tsx between the main container
// and the chat box. What it bends is a picture: the white page with what is
// in the main container drawn where it is (the library's own snapshot of
// each). It holds no GPU till a phone pairs or a mode is picked, and lets it
// go a while after the wave.
export function PairWave() {
    const layer = useRef<HTMLDivElement>(null);
    useEffect(() => {
        const root = layer.current;
        if (!root) return;
        const wave = new WaveController(root, root);
        wave.update({
            type: 'vertical',
            palette: 'colorful',
            live: false,
            prewarm: false,
            resolution: Math.min(2, window.devicePixelRatio || 1),
            capture: async ({ width, height, scale, background }) => {
                const pic = document.createElement('canvas');
                pic.width = Math.round(width * scale);
                pic.height = Math.round(height * scale);
                const g = pic.getContext('2d');
                if (!g) return pic;
                g.fillStyle = background;
                g.fillRect(0, 0, pic.width, pic.height);
                let n = 0;
                for (const el of underWave()) {
                    const r = el.getBoundingClientRect();
                    if (!r.width || !r.height) continue;
                    // Pinned to the picture's corner, as the library pins its own
                    // element: else the title keeps its fixed left and the chat its
                    // negative margin, and the bent text lands off the real one.
                    const pin = {
                        position: 'absolute', left: '0', top: '0', right: 'auto', bottom: 'auto', margin: '0',
                        transform: 'none', translate: 'none', rotate: 'none', scale: 'none', opacity: '1', visibility: 'visible',
                        width: r.width + 'px', height: r.height + 'px', 'box-sizing': 'border-box',
                        'min-width': '0', 'min-height': '0', 'max-width': 'none', 'max-height': 'none',
                    };
                    // Only the turns in view are pictured (a 60-turn chat took 200 ms):
                    // the rest are left out, and #chatPast keeps its height and starts
                    // its first one where it is. Its last turn's bottom margin passes
                    // through it in the page and spaces the live turn; the picture
                    // loses that, so #chatPast carries it there.
                    const past = el.querySelector('#chatPast');
                    const left = new Set<Element>();
                    let keep: Record<string, string> | undefined;
                    if (past) {
                        const off = (t: Element) => {
                            const b = t.getBoundingClientRect();
                            return b.bottom <= r.top || b.top >= r.bottom;
                        };
                        let first: Element | null = null;
                        for (const t of Array.from(past.children)) {
                            if (off(t)) left.add(t);
                            else if (!first) first = t;
                        }
                        const live = document.getElementById('liveTurn');
                        if (live && off(live)) left.add(live);
                        const pr = past.getBoundingClientRect();
                        const last = past.lastElementChild;
                        keep = {
                            'box-sizing': 'border-box',
                            height: pr.height + 'px',
                            'padding-top': (first ? first.getBoundingClientRect().top - pr.top - parseFloat(getComputedStyle(first).marginTop) : 0) + 'px',
                            'margin-bottom': last ? getComputedStyle(last).marginBottom : '0px',
                        };
                    }
                    const shot = await snapshot(el, {
                        width: r.width, height: r.height, scale, background,
                        skip: (m) => left.has(m),
                        force: (m) => (m === el ? pin : m === past ? keep : undefined),
                    });
                    // Each picture is white where it has nothing: a second one (Coder's
                    // terminal, after "Made to do...") goes on with darken, so its
                    // white leaves the first as it is.
                    g.globalCompositeOperation = n++ ? 'darken' : 'source-over';
                    g.drawImage(shot.canvas, Math.round(r.left * scale), Math.round(r.top * scale));
                }
                return pic;
            },
            // The chat box stands over the wave while it goes (chat_input.css).
            onFinish: () => root.classList.remove('on'),
        });
        // What the picture shows, written on the layer: the library takes its
        // picture again when something in its layer changes, so a view changed
        // meanwhile (the chat scrolled, the window or the bar resized, a new
        // turn) is pictured afresh when the wave goes.
        const seen = () => {
            const shows = underWave().map((el) => {
                const r = el.getBoundingClientRect();
                return [el.id, r.left, r.top, r.width, r.height, el.scrollTop, el.scrollHeight].join(' ');
            }).join(' | ');
            if (root.dataset.shows !== shows) root.dataset.shows = shows;
        };
        // The picture is taken while a phone pairs, once the glow has come in
        // (0.6 s) and the page has a moment: taken as the wave starts, it held
        // the wave's first frames. Pairing over with no wave: the GPU goes a
        // while after, as after one.
        let pairing = false;
        const quitPairing = onPairing((on) => {
            pairing = on;
            if (!pairing) {
                if (!root.classList.contains('on')) wave.reset();
                return;
            }
            const take = () => {
                if (!pairing) return;
                seen();
                void wave.prepare();
            };
            window.setTimeout(() => {
                if (typeof window.requestIdleCallback === 'function') window.requestIdleCallback(take, { timeout: 600 });
                else take();
            }, 600);
        });
        const play = () => {
            const from = document.querySelector('#chatWrapper .chat-box-stack');
            if (!from) return;
            seen();
            wave.play({ source: from, focus: null });
            // After play(): a change in the layer before it would have the
            // picture taken again, at the wave's start.
            root.classList.add('on');
        };
        // Any mode picked (owner, 2026-12-14: "i moved to any mode bascially i
        // get the wave"; the mode changes only before a chat's first task): a
        // pick of yours ('agentmode:changed'; New chat and a reopened chat set
        // the picker silently, 'agentmode:set'). The wave goes the moment that
        // mode's bot starts out from behind the bar ('modebot:out',
        // mode_bot.js): "the bot land new from left, that animation". A
        // phone's mode (Mobile use, Daisy chain) waves once it has paired
        // instead; the same pick again, none. Coder's terminal is there at
        // once when it is picked; when Coder is left it slides away (0.55 s,
        // cli/cli_stage.css), and the wave waits for that. Its picture is
        // taken first, so it starts with its lens; a wave still going gives way
        // to it (play() starts it afresh).
        let mode = 'computer';
        let pick = 'computer/thispc';   // the picker's own start (agent_mode.js)
        let want = '';
        let still = 0;
        let soon = 0;
        const picked = (e: Event) => {
            const d = (e as CustomEvent<{ mode?: string; sub?: string | null }>).detail || {};
            const to = d.mode || '';
            const from = mode;
            const was = pick;
            mode = to;
            pick = to + '/' + (d.sub || 'none');
            want = '';
            window.clearTimeout(soon);
            if (pick === was || to === 'mobile' || pick === 'computer/daisy') return;
            want = to;
            still = performance.now() + (from === 'coder' ? 650 : 0);
        };
        const botOut = (e: Event) => {
            const kind = ((e as CustomEvent<{ kind?: string }>).detail || {}).kind || '';
            if (!want || kind !== want) return;
            want = '';
            soon = window.setTimeout(async () => {
                if (mode !== kind) return;
                seen();
                await wave.prepare();
                if (mode === kind) play();
            }, Math.max(0, still - performance.now()));
        };
        const set = () => {
            want = '';
            window.setTimeout(() => {
                const wrap = document.getElementById('agentModeWrap');
                if (!wrap || !wrap.dataset.mode) return;
                mode = wrap.dataset.mode;
                pick = mode + '/' + (wrap.dataset.sub || 'none');
            }, 0);
        };
        document.addEventListener('phone:paired', play);
        // Heard before mode_bot.js hears it: with no bot out (a chat with
        // turns), Coder's comes out within that very call.
        window.addEventListener('agentmode:changed', picked, true);
        document.addEventListener('modebot:out', botOut);
        document.addEventListener('agentmode:set', set);
        return () => {
            quitPairing();
            window.clearTimeout(soon);
            document.removeEventListener('phone:paired', play);
            window.removeEventListener('agentmode:changed', picked, true);
            document.removeEventListener('modebot:out', botOut);
            document.removeEventListener('agentmode:set', set);
            wave.destroy();
        };
    }, []);
    return <div className="pair-wave" ref={layer}></div>;
}

export function ChatInput() {
    return (
        <div className="chat-container-content">
            {/* New Output Stream Area */}
            <div className="output-stream-area">
                <div className="welcome-overlay" id="welcomeOverlay">
                    <div className="welcome-eye"></div>
                    <div className="welcome-eye"></div>
                    <div className="welcome-glow"></div>
                </div>
                <div className="milestone-stream" id="milestoneStream"></div>
            </div>

            {/* CLI streaming area: takes over the chat box during cli_await */}
            <div className="cli-stream-area" id="cliStreamArea">
                <div className="cli-stream-list" id="cliStreamList"></div>
            </div>

            {/* The strip and the chat box, in the glow of Daisy chain's pairing and of a run (PairBeam). */}
            <PairBeam>
            {/* The strip above the chat box: always there, in every mode, as wide as
                the chat box, round on top, its bottom behind the chat box
                (chat_input.css). In its row, from the left: the picker, and right of
                it, only while a run goes (.active): the thinking orb
                (thinking_orb/thinking_orb.js, mounted by chat_input.js), "Agent
                running…" shimmering (thinking_orb/shimmer.css), then the agent's
                live text.

                The picker is two rows, of which the strip shows the one that is on,
                with the caret of the model and mode pickers. A click turns the caret
                over and the whole strip comes up a little: the other row stands with
                it, one under the other, the tick on the one that is on. Picking one
                brings the strip back down (strip_picker.js). Which two rows, by the mode
                (data-group, set by strip_picker.js): Full control / Agent screen in
                Computer use, Headful / Headless in Browser, Real device / Simulation
                in Mobile use, Auto / Manual in Coder.

                While the agent asks the user (its user_choice tool, or app_exchange
                on the Agent screen), the strip slides up and holds the pop-up in place
                of its row, then slides back down once it is answered (popup/popup.tsx). */}
            <div className="agent-response-strip" id="agentResponseStrip" data-group="control" data-control={PICK_CONTROL[0]}>
                <Popup />
                <div className="pick-row">
                    <div className="pick-options" id="pickMenu" role="menu">
                        {PICK_CONTROL.map((value, at) => (
                            <button key={value} className={at ? 'pick-option' : 'pick-option selected'} data-group="control" data-value={value} role="menuitemradio" aria-checked={!at} type="button">
                                {value === 'full' ? <>{PICK_PC}<span>Full control</span></> : <>{PICK_BOX}<span>Agent screen</span></>}{PICK_MARK}
                            </button>
                        ))}
                        <button className="pick-option selected" data-group="browser" data-value="headful" role="menuitemradio" aria-checked="true" type="button">{PICK_WINDOW}<span>Headful</span>{PICK_MARK}</button>
                        <button className="pick-option" data-group="browser" data-value="headless" role="menuitemradio" aria-checked="false" type="button">{PICK_NO_WINDOW}<span>Headless</span>{PICK_MARK}</button>
                        <button className="pick-option selected" data-group="phone" data-value="hardware" role="menuitemradio" aria-checked="true" type="button">{PICK_PHONE}<span>Real device</span>{PICK_MARK}</button>
                        <button className="pick-option" data-group="phone" data-value="simulation" role="menuitemradio" aria-checked="false" type="button">{PICK_SIM_PHONE}<span>Simulation</span>{PICK_MARK}</button>
                        <button className="pick-option selected" data-group="input" data-value="auto" role="menuitemradio" aria-checked="true" type="button">{PICK_AUTO}<span>Auto</span>{PICK_MARK}</button>
                        <button className="pick-option" data-group="input" data-value="manual" role="menuitemradio" aria-checked="false" type="button">{PICK_MANUAL}<span>Manual</span>{PICK_MARK}</button>
                    </div>
                    <div className="strip-run">
                        <canvas className="agent-orb" width="40" height="40" aria-hidden="true"></canvas>
                        <span className="agent-label t-shimmer" data-text="Agent running…">Agent running…</span>
                        <span className="agent-text" id="agentText"></span>
                    </div>
                </div>
            </div>

            {/* Composer that collapses on send. IDLE: a ONE-line textarea on top (grows
                upward as you type) with a tools row below it: the model picker + send/stop
                orb grouped at the RIGHT (the empty left of that row is room for future
                tools). ON SEND: the text shrinks to one line and the tools row is pushed UP
                to sit beside it, so the whole thing becomes a single slim row; the grey
                send orb morphs into the glowing stop orb (same slot, crossfade). */}
            <div className="input-area-wrapper">
                <textarea className="chat-input" placeholder="Select a model in Settings to start..." rows={1} disabled></textarea>

                <div className="input-toolbar">
                    {/* Wireless / Wired flip: Mobile use and Computer use (chat_input.css
                        shows it from the composer's data-agent-mode), in the Fast / Quality
                        pill's own look: Wi-Fi = Wireless, plug = Wired, the label over it saying
                        "Mobile via: Wi-Fi" or "Mobile via: Wired". How the phone connects, Android
                        or iPhone (link_toggle.js). Left of Fast / Quality, so nothing else moves
                        when it shows. Defaults to Wired, the cable: Wi-Fi only when picked. */}
                    <button className="fast-quality-toggle link-toggle wired" id="linkToggle" type="button" role="switch" aria-checked="true" aria-label="Mobile via: Wi-Fi / Wired">
                        <span className="fq-label lk-label-wireless" aria-hidden="true">Mobile via: Wi-Fi</span>
                        <span className="fq-label lk-label-wired" aria-hidden="true">Mobile via: Wired</span>
                        <span className="fq-thumb"></span>
                        <span className="fq-icon lk-wifi">
                            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                                <path d="M12 20h.01" /><path d="M2 8.82a15 15 0 0 1 20 0" />
                                <path d="M5 12.859a10 10 0 0 1 14 0" /><path d="M8.5 16.429a5 5 0 0 1 7 0" />
                            </svg>
                        </span>
                        <span className="fq-icon lk-plug">
                            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                                <path d="M12 22v-5" /><path d="M9 8V2" /><path d="M15 8V2" />
                                <path className="lk-plug-body" d="M18 8v5a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V8Z" />
                            </svg>
                        </span>
                    </button>

                    {/* Fast / Quality flip: UI-ONLY toggle (future feature slot, nothing
                        wired behind it yet). Amber bolt = Fast, purple sparkles = Quality;
                        the white thumb spring-bounces across and a small label floats up
                        above the pill on flip/hover. Defaults to Quality. */}
                    <button className="fast-quality-toggle quality" id="fastQualityToggle" type="button" role="switch" aria-checked="true" aria-label="Fast / Quality mode">
                        <span className="fq-label fq-label-fast" aria-hidden="true">Fast</span>
                        <span className="fq-label fq-label-quality" aria-hidden="true">Quality</span>
                        <span className="fq-thumb"></span>
                        <span className="fq-icon fq-zap">
                            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2" /></svg>
                        </span>
                        <span className="fq-icon fq-sparkles">
                            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                                <path className="fq-spark-main" d="M9.937 15.5A2 2 0 0 0 8.5 14.063l-6.135-1.582a.5.5 0 0 1 0-.962L8.5 9.936A2 2 0 0 0 9.937 8.5l1.582-6.135a.5.5 0 0 1 .963 0L14.063 8.5A2 2 0 0 0 15.5 9.937l6.135 1.581a.5.5 0 0 1 0 .964L15.5 14.063a2 2 0 0 0-1.437 1.437l-1.582 6.135a.5.5 0 0 1-.963 0z" />
                                <path d="M20 3v4" /><path d="M22 5h-4" />
                                <path d="M4 17v2" /><path d="M5 18H3" />
                            </svg>
                        </span>
                    </button>

                    {/* The memory ring, right after the Fast/Quality toggle, so Coder
                        (where the toggle fades out) leaves no gap before the model picker. */}
                    <MemoryBar />

                    {/* Model picker (drop-up): at the right, just left of the send orb. The
                        label shows the active provider until a model is picked, then the model
                        name. Wired by script.js (wireChatDropdown). Kept a descendant of
                        .input-area-wrapper so the :has(.chat-model-dropdown.open) z-index lift
                        still resolves. */}
                    <div className="model-dropdown chat-model-dropdown" id="chatModelDropdown">
                        <button className="model-dropdown-trigger" type="button" aria-label="Select model">
                            <span className="model-dropdown-value placeholder">select model</span>
                            {/* Same mark as the Computer/Mobile use picker's .am-chev: a single
                                caret that flips 180° on open, so the two drop-ups across the row
                                behave alike. */}
                            <svg className="chat-dropdown-chevron" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="M18 15l-6-6-6 6" /></svg>
                        </button>
                        <div className="model-dropdown-menu"></div>
                    </div>

                    {/* Thinking (drop-up): right after the model picker, so it keeps its
                        place. The picked model's levels, lowest first, from
                        llm_provider/thinking.json (the providers list). It starts on the
                        lowest that thinks, and a new model starts there again; the task
                        takes it along (chat_input.js). Hidden for a model with no levels.
                        Wired by script.js (wireChatDropdown), like the model picker. */}
                    <div className="model-dropdown chat-model-dropdown chat-thinking-dropdown" id="chatThinkingDropdown" hidden>
                        <button className="model-dropdown-trigger" type="button" aria-label="Thinking level">
                            <svg className="chat-thinking-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                                <path d="M12 5a3 3 0 1 0-5.997.125 4 4 0 0 0-2.526 5.77 4 4 0 0 0 .556 6.588A4 4 0 1 0 12 18Z" />
                                <path d="M12 5a3 3 0 1 1 5.997.125 4 4 0 0 1 2.526 5.77 4 4 0 0 1-.556 6.588A4 4 0 1 1 12 18Z" />
                                <path d="M15 13a4.5 4.5 0 0 1-3-4 4.5 4.5 0 0 1-3 4" />
                            </svg>
                            <span className="model-dropdown-value placeholder">Thinking</span>
                            <svg className="chat-dropdown-chevron" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="M18 15l-6-6-6 6" /></svg>
                        </button>
                        <div className="model-dropdown-menu"></div>
                    </div>

                    {/* The mic, just left of the send orb, in Computer use. */}
                    <MicButton />

                    {/* Orb slot: the send orb (idle) and stop orb (running) are overlaid here
                        and crossfade into one another so the same-shape circles read as one morph. */}
                    <div className="input-orb-slot">
                        {/* Send orb: embeds send_button.html (grey, idle). Clicking it sends. */}
                        <iframe id="sendBtnFrame" className="send-agent-frame" src="chat_input/send_button.html" title="Send" scrolling="no" frameBorder="0"></iframe>
                        {/* Stop Agent Orb Button: embeds pc_button.html (glowing, agent running). */}
                        <iframe id="stopBtnFrame" className="stop-agent-frame" src="chat_input/pc_button.html" title="Stop Agent" scrolling="no" frameBorder="0"></iframe>
                        {/* The frames are bigger than the orb and take no clicks; this is the
                            orb's click target (chat_input.js presses the showing orb). */}
                        <button id="orbHit" className="orb-hit" type="button" tabIndex={-1} aria-label="Send / stop agent"></button>
                    </div>
                </div>

                {/* The agent mode picker, the composer's bottom-left control. */}
                <AgentMode />

                {/* The row a click on the mic puts in the chat box's place. */}
                <VoiceBar agentScreen={<>{PICK_BOX}<span>Agent screen</span></>} fullControl={<>{PICK_PC}<span>Full control</span></>} />
            </div>
            </PairBeam>
        </div>
    );
}
