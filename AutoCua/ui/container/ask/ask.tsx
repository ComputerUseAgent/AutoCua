// The ask container: the questions the agent asked in this run, numbered, each
// with the user's answer under it ("Selected: <option>" or "Your answer:
// <what they wrote>"). In the live turn (#liveTurn, index.tsx) above the tool
// box (the screen and the tool chain): it pushes that box and the run's bot
// down, and stays for the rest of the run. ask.css draws it, with the old
// Agent Notes stage's numbered rows as the look.
//
// Who fills it: the question box in the strip above the chat box
// (chat_input/user_choice/user_choice.tsx), for the browser agent's
// user_choice and ask_user tools (a Browser run from the app):
//   askAdd(question): a new question, HTML that ui/markdown.py made from the
//     agent's Markdown, escaped there.
//   askAnswer(answer): the user's answer to the last one.
// window.clearAsks(): empty it (chat_input.js resetChatUi: a new task, New
// chat, another chat). A sent task's turn keeps its copy (chat_scroll.js
// archiveLive).
import { useLayoutEffect, useRef, useSyncExternalStore } from 'react';
import { flushSync } from 'react-dom';

// `html`: an option's HTML (ui/markdown.py); `text`: what the user wrote.
type Answer = { label: string; html?: string; text?: string };
type Ask = { question: string; answer: Answer | null };

declare global {
    interface Window {
        clearAsks: () => void;
    }
}

// The slide: the question box's own curve and time (user_choice.tsx), so
// the two move together.
const EASE = 'cubic-bezier(0.25, 0.8, 0.25, 1)';
const TIME = 340;

let asks: Ask[] = [];
const listeners = new Set<() => void>();
const set = (next: Ask[]) => {
    asks = next;
    listeners.forEach((l) => l());
};
const subscribe = (l: () => void) => {
    listeners.add(l);
    return () => { listeners.delete(l); };
};

export function askAdd(question: string) {
    set([...asks, { question, answer: null }]);
}
export function askAnswer(answer: Answer) {
    const last = asks[asks.length - 1];
    if (last && !last.answer) set([...asks.slice(0, -1), { ...last, answer }]);
}
// At once, so the turn is measured without it right after (chat_scroll.js toLive).
window.clearAsks = () => {
    if (asks.length) flushSync(() => set([]));
};

export function AskContainer() {
    const list = useSyncExternalStore(subscribe, () => asks);
    const slot = useRef<HTMLDivElement>(null);
    const shown = useRef(0);        // its height after its last change

    // A question or an answer came: its height slides from what it was to
    // what it is now, before paint, so what is under it moves down smoothly.
    // Emptied: at once, with the rest of the turn.
    useLayoutEffect(() => {
        const el = slot.current;
        if (!el) return;
        const running = el.getAnimations();
        const from = running.length ? el.getBoundingClientRect().height : shown.current;
        running.forEach((a) => a.cancel());
        const to = el.getBoundingClientRect().height;
        shown.current = to;
        if (!list.length || from === to) return;
        const still = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
        el.animate(
            [
                { height: from + 'px', opacity: from ? 1 : 0, overflow: 'hidden' },
                { height: to + 'px', opacity: 1, overflow: 'hidden' },
            ],
            { duration: still ? 0 : TIME, easing: EASE },
        );
    }, [list]);

    return (
        <div className={'container-zone ask-container' + (list.length ? '' : ' is-empty')} id="askContainer"
             ref={slot} aria-label="The agent's questions" aria-live="polite">
            <div className="ask-box">
                {list.map((a, i) => (
                    <div key={i} className="ask-item">
                        <div className="ask-row">
                            <span className="ask-num">{i + 1}.</span>
                            <div className="ask-question md" dangerouslySetInnerHTML={{ __html: a.question }} />
                        </div>
                        {a.answer && (
                            <div className="ask-answer">
                                <span className="ask-label">{a.answer.label}:</span>{' '}
                                {a.answer.html != null
                                    ? <span className="md" dangerouslySetInnerHTML={{ __html: a.answer.html }} />
                                    : <span>{a.answer.text}</span>}
                            </div>
                        )}
                    </div>
                ))}
            </div>
        </div>
    );
}
