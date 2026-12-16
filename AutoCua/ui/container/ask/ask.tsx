// The ask container: the questions the agent asked in this run, each with the
// user's answer under it, indented on a rounded L line (the option they
// picked, or what they wrote). In the live turn (#liveTurn, index.tsx) above
// the tool box (the screen and the tool chain): it pushes that box and the
// run's bot down, and stays for the rest of the run. ask.css draws it.
//
// Who fills it: the pop-up in the strip above the chat box
// (chat_input/popup/popup.tsx), for the browser agent's
// user_choice and ask_user tools (a Browser run from the app) and Computer
// use's ask_user and app_exchange (the Agent screen). user_choice's
// question shows in that box and comes here with its answer (or alone, when
// the run stops first); ask_user's comes at once and its answer later:
//   askAdd(question, time?): a new question, HTML that ui/markdown.py made
//     from the agent's Markdown, escaped there.
//   askAnswer(answer, time?): the user's answer to the last one.
//   time: how long it slides in (the pop-up's quick close passes its own).
// window.clearAsks(): empty it (chat_input.js resetChatUi: a new task, New
// chat, another chat). A sent task's turn keeps its copy (chat_scroll.js
// archiveLive).
// window.askRestore(saved): a reopened chat's last turn shows its run's
// questions again (chat.js), from its saved row (service.py asks), at once.
import { useLayoutEffect, useRef, useSyncExternalStore } from 'react';
import { flushSync } from 'react-dom';

// `html`: an option's HTML (ui/markdown.py); `text`: what the user wrote.
type Answer = { html?: string; text?: string };
type Ask = { question: string; answer: Answer | null };

// A question as the chat saved it (service.py _render_exchange_html).
type Saved = { question_html?: string; answer_html?: string; answer_text?: string };

declare global {
    interface Window {
        clearAsks: () => void;
        askRestore: (saved: Saved[]) => void;
    }
}

// The slide: the pop-up's own curve and time (popup.tsx), so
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

// How long the next change slides.
let next = TIME;
export function askAdd(question: string, time = TIME) {
    next = time;
    set([...asks, { question, answer: null }]);
}
export function askAnswer(answer: Answer, time = TIME) {
    const last = asks[asks.length - 1];
    if (!last || last.answer) return;
    next = time;
    set([...asks.slice(0, -1), { ...last, answer }]);
}
// At once, so the turn is measured without it right after (chat_scroll.js toLive).
window.clearAsks = () => {
    if (asks.length) flushSync(() => set([]));
};
// No slide for what was already there: the reopened view is placed at once.
let quiet = false;
window.askRestore = (saved) => {
    const list = (Array.isArray(saved) ? saved : []).map((a) => ({
        question: String(a?.question_html ?? ''),
        answer: a?.answer_html != null ? { html: String(a.answer_html) }
            : a?.answer_text != null ? { text: String(a.answer_text) } : null,
    }));
    quiet = true;
    flushSync(() => set(list));
    quiet = false;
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
        const still = quiet || window.matchMedia('(prefers-reduced-motion: reduce)').matches;
        el.animate(
            [
                { height: from + 'px', opacity: from ? 1 : 0, overflow: 'hidden' },
                { height: to + 'px', opacity: 1, overflow: 'hidden' },
            ],
            { duration: still ? 0 : next, easing: EASE },
        );
    }, [list]);

    return (
        <div className={'container-zone ask-container' + (list.length ? '' : ' is-empty')} id="askContainer"
             ref={slot} aria-label="The agent's questions" aria-live="polite">
            <div className="ask-box">
                {list.map((a, i) => (
                    <div key={i} className="ask-item">
                        <div className="ask-question md" dangerouslySetInnerHTML={{ __html: a.question }} />
                        {a.answer && (a.answer.html != null
                            ? <div className="ask-answer md" dangerouslySetInnerHTML={{ __html: a.answer.html }} />
                            : <div className="ask-answer">{a.answer.text}</div>)}
                    </div>
                ))}
            </div>
        </div>
    );
}
