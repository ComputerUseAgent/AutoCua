// Voice mode: everything of it is in this folder, the page only has its parts
// put in: the mic (MicButton) and the row that a click on it puts in the chat
// box's place (VoiceBar), both by chat_input/chat_input.tsx, and the title
// (VoiceTitle) by index.tsx. Computer use only, in This PC and Daisy chain.
// One switch for all of it: VoiceBar's `on`, body.voice-on for the looks
// (voice_mode.css). Only the look so far: nothing listens yet.
import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { createPortal, flushSync } from 'react-dom';
import { VoiceFace } from './voice_face.tsx';
import { startGlow } from './voice_glow.ts';

declare global {
    interface Window {
        agentControl?: () => string;
    }
}

export function MicButton() {
    return (
        <button className="mic-button" id="micButton" type="button" aria-label="Voice"
                onClick={() => document.dispatchEvent(new Event('voicemode:open'))}>
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                <path d="M12 19v3" /><path d="M19 10v2a7 7 0 0 1-14 0v-2" />
                <rect x="9" y="2" width="6" height="13" rx="3" />
            </svg>
        </button>
    );
}

// What "Made to do..." turns into while voice is on.
export function VoiceTitle() {
    return <div className="welcome-hero-title voice-title">Voice computer use</div>;
}

// The page's dark grey while voice is on (voice_mode.css), for the window's
// strip over the page (desktop/main.js).
const DARK = '#131315';

// No microphone yet: what the glow moves by is the sample sentence of the
// owner's Voice page, "Set a timer for ten minutes and remind me to water the
// plants", word by word and syllable by syllable, over and over.
function sampleVoice() {
    const words: number[][] = [];
    let end = 0.9;
    [1, 1, 2, 1, 1, 3, 1, 2, 1, 1, 2, 1, 1].forEach((syllables, i) => {
        const from = end;
        end += 0.1 + syllables * 0.15 + ((i * 37) % 5) * 0.012;
        words.push([from, end, syllables]);
        end += 0.05 + ((i * 53) % 4) * 0.015;
    });
    const began = performance.now();
    return () => {
        const t = ((performance.now() - began) / 1000) % (end + 0.5);
        const word = words.find(([from, to]) => t >= from && t < to);
        if (!word) return 0;
        const syllable = ((t - word[0]) / (word[1] - word[0]) * word[2]) % 1;
        return 0.55 * Math.sin(Math.PI * syllable) ** 0.6 * (0.78 + 0.22 * Math.sin(t * 29));
    };
}

// The mic and the cross each put something else under the mouse: the next
// presses of a double click count for nothing. One on the cross would send the
// text that waits in the chat box, Send comes back partly under it.
function oneClick() {
    const next = (e: MouseEvent) => {
        if (e.detail > 1) e.stopPropagation();
        else document.removeEventListener('click', next, true);
    };
    document.addEventListener('click', next, true);
}

// The row, at once: where the agent works, as picked in the strip
// (strip_picker.js), on the left; the agent's round head in the middle
// (voice_face.tsx); the cross on the right, which brings everything back as it
// was. The chat box is only hidden meanwhile: its place, its size and its text
// stay. Behind it all, in the wave's container (PairWave), the "Listening"
// glow (voice_glow.ts).
export function VoiceBar({ agentScreen, fullControl }: { agentScreen: ReactNode; fullControl: ReactNode }) {
    const [on, setOn] = useState(false);
    const glow = useRef<HTMLCanvasElement>(null);
    // All back before the next line of the caller runs: New chat puts the caret
    // in the chat box right after, and a hidden box does not take it.
    const close = () => flushSync(() => setOn(false));
    useEffect(() => {
        // Never over a run: its Stop is in the chat box.
        const open = () => { if (!document.querySelector('.chat-input.agent-active')) setOn(true); };
        document.addEventListener('voicemode:open', open);
        // Another chat or a new one opens, a task starts (from Telegram too).
        document.addEventListener('chat:opened', close);
        document.addEventListener('agentmode:lock', close);
        return () => {
            document.removeEventListener('voicemode:open', open);
            document.removeEventListener('chat:opened', close);
            document.removeEventListener('agentmode:lock', close);
        };
    }, []);
    useLayoutEffect(() => {
        if (!on) return;
        const page = document.body.classList;
        page.add('voice-on');
        // The left bar minimises, by its own button; if it was open, it opens
        // again after.
        const bar = document.getElementById('leftBarToggle');
        const wasOpen = !page.contains('left-bar-collapsed');
        if (wasOpen) bar?.click();
        oneClick();
        const quiet = startGlow(glow.current!, sampleVoice());
        return () => {
            quiet();
            page.remove('voice-on');
            if (wasOpen && page.contains('left-bar-collapsed')) bar?.click();
            oneClick();
        };
    }, [on]);
    if (!on) return null;
    const full = window.agentControl?.() === 'full';
    return (
        <div className="voice-bar">
            <meta name="theme-color" content={DARK} />
            {/* data-dw-skip: no change of the wave's own picture (PairWave) */}
            {createPortal(
                <canvas className="voice-glow" width="300" height="440" ref={glow} data-dw-skip="" aria-hidden="true"></canvas>,
                document.querySelector('.pair-wave')!,
            )}
            <span className={full ? 'voice-where full' : 'voice-where'}>{full ? fullControl : agentScreen}</span>
            <VoiceFace />
            <button className="voice-close" type="button" aria-label="Close voice" onClick={close}>
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true"><path d="M18 6L6 18" /><path d="M6 6l12 12" /></svg>
            </button>
        </div>
    );
}
