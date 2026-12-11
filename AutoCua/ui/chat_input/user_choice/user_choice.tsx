// The answer box of the agent's `user_choice` and `ask_user` tools (the
// browser agent's tool registry, AutoCua/browser/tool_registry/service.rs).
// It lives inside the strip above the chat box (chat_input.tsx,
// #agentResponseStrip): when a question comes, the strip slides up and holds
// it in place of its row (Headful / Headless and the run's words go
// meanwhile), and on Submit it slides back down to that row. One surface, no
// line between. This box has the question on top, its 1 to 3 options (the
// first is the one the agent recommends), then one more row where the user
// writes their own answer ("Your opinion", up to three lines), and Submit.
// The question goes up to the ask container above the tool box
// (container/ask/ask.tsx) only with its answer. user_choice.css draws it. It
// has a folder of its own because Computer use will ask its questions here
// too.
//
// The agent's side (ui/service.py ask_in_page, a Browser run from the app) calls:
//   window.showUserChoice({question, options}): show it. `question` and each
//     option are HTML that ui/markdown.py made from the agent's Markdown
//     (render for the question, render_inline for an option), escaped there,
//     so they go in as they are and the shared .md styles draw them. An empty
//     option is left out, and at most three are shown. ask_user sends no
//     options: this box does not show, the question goes in the ask container
//     at once, the chat box opens as when the run is done (chat_input.js
//     chatAnswerOpen), and what the user sends there is the answer
//     (window.sendUserAnswer).
//   window.hideUserChoice(): slide it away without an answer (the run ended,
//     chat_input.js restoreIdle). The question goes to the ask container with
//     no answer, as the saved chat shows it.
// Submit sends {pick, text} to /api/user-answer, where the run waits, puts the
// question and the answer under it in the ask container, fires
// 'userchoice:submit' on document with {pick, text}, then the strip slides
// back down: pick is the row's number, text the option's words, or what the
// user wrote when pick is the last row (the one after the options).
//
// Keys, while the box has the focus (it takes it when it shows): a row's
// number picks it (the last one puts the cursor in its box), Enter submits,
// Alt+Enter (or Shift+Enter) starts a new line in the user's own answer.
import { useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react';
import type { KeyboardEvent } from 'react';
import { askAdd, askAnswer } from '../../container/ask/ask.tsx';

// saved: a question its run left waiting, asked again in a reopened chat
// (chat.js): no run waits on it, the answer is the chat's next request.
type Choice = { question: string; options: string[]; saved?: boolean };
type Shown = { question: string; options: string[]; seq: number };
type State = { choice: Shown | null; closing: boolean };

declare global {
    interface Window {
        showUserChoice: (choice: Choice) => void;
        hideUserChoice: () => void;
        chatAnswerOpen?: (saved?: boolean) => void;
        sendUserAnswer: (text: string) => void;
        questionWaiting: () => boolean;
    }
}

// The slide: the composer's own curve and time (chat_input.css, 0.34s).
const EASE = 'cubic-bezier(0.25, 0.8, 0.25, 1)';
const TIME = 340;

// What the box shows, kept outside React so a call made before the page is
// drawn is not lost. Each show gets a new seq, so a new question starts with
// nothing picked and an empty box. `closing`: it is sliding down.
let state: State = { choice: null, closing: false };
let seq = 0;
// A run waits on the question shown (chat.js: another chat leaves it waiting).
let waiting = false;
window.questionWaiting = () => waiting;
const listeners = new Set<() => void>();
const set = (next: State) => {
    state = next;
    listeners.forEach((l) => l());
};
const subscribe = (l: () => void) => {
    listeners.add(l);
    return () => { listeners.delete(l); };
};

// The question shown in this box, not in the ask container yet: it goes
// there with its answer, or alone when the box goes without one.
let held = '';
const release = () => {
    if (held) askAdd(held);
    held = '';
};

window.showUserChoice = (choice) => {
    waiting = !choice?.saved;
    const question = String(choice?.question ?? '');
    const options = (Array.isArray(choice?.options) ? choice.options : [])
        .map((o) => String(o ?? ''))
        .filter((o) => o.trim() !== '')
        .slice(0, 3);
    release();
    // ask_user: answered in the chat box, the question above meanwhile.
    if (!options.length && window.chatAnswerOpen) {
        if (question.trim() !== '') askAdd(question);
        window.chatAnswerOpen(!!choice?.saved);
        return;
    }
    held = question.trim() !== '' ? question : '';
    set({ choice: { question: held, options, seq: ++seq }, closing: false });
};
// The answer to the waiting run (ui/service.py /api/user-answer).
const post = (pick: number, text: string) => {
    waiting = false;
    fetch('/api/user-answer', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ pick, text }),
    }).catch((err) => console.error('Error sending the answer:', err));
};
// ask_user's answer, sent from the chat box (chat_input.js): row 1 is the
// user's own words when there are no options.
window.sendUserAnswer = (text) => {
    post(1, text);
    askAnswer({ text });
};
window.hideUserChoice = () => {
    waiting = false;
    release();
    if (state.choice && !state.closing) set({ choice: state.choice, closing: true });
};
// The slide down is over: the box goes, unless another question came meanwhile.
const gone = (n: number) => {
    if (state.choice && state.choice.seq === n) set({ choice: null, closing: false });
};

export function UserChoice() {
    const { choice, closing } = useSyncExternalStore(subscribe, () => state);
    return choice ? <ChoiceBox key={choice.seq} choice={choice} closing={closing} /> : null;
}

function ChoiceBox({ choice, closing }: { choice: Shown; closing: boolean }) {
    const own = choice.options.length + 1;      // the user's own row comes last
    const [pick, setPick] = useState(0);        // 0: nothing picked yet
    const [words, setWords] = useState('');
    const box = useRef<HTMLDivElement>(null);
    const input = useRef<HTMLTextAreaElement>(null);

    // The user's own box grows with its lines, up to three (user_choice.css
    // max-height), then scrolls.
    useLayoutEffect(() => {
        const el = input.current;
        if (!el) return;
        el.style.height = 'auto';
        el.style.height = el.scrollHeight + 'px';
    }, [words]);

    // Up: the strip's row folds away while the box opens, both at once,
    // so the strip grows from its row to the box in one move. Before
    // paint, so nothing shows at full size first.
    useLayoutEffect(() => {
        const el = box.current;
        if (!el) return;
        const { strip, row } = parts(el);
        const rowH = row ? row.getBoundingClientRect().height : 0;
        if (strip) {
            strip.classList.remove('open');     // the picker, if it was up
            strip.classList.add('asking');      // the row folded (user_choice.css)
        }
        slide(el, 0, el.getBoundingClientRect().height);
        if (row) slide(row, rowH, 0);
        el.focus({ preventScroll: true });
    }, []);

    // Down: the box closes while the row comes back, then it goes.
    useLayoutEffect(() => {
        if (!closing) return;
        const el = box.current;
        if (!el) return;
        const { strip, row } = parts(el);
        const h = el.getBoundingClientRect().height;
        if (strip) strip.classList.remove('asking');
        if (row) slide(row, 0, row.getBoundingClientRect().height);
        const end = () => gone(choice.seq);
        slide(el, h, 0, true).finished.then(end, end);
    }, [closing]);

    const ready = pick > 0 && (pick !== own || words.trim() !== '');

    const submit = () => {
        if (!ready || closing) return;
        const text = pick === own ? words.trim() : plain(choice.options[pick - 1]);
        post(pick, text);
        release();
        askAnswer(pick === own ? { text } : { html: choice.options[pick - 1] });
        document.dispatchEvent(new CustomEvent('userchoice:submit', { detail: { pick, text } }));
        window.hideUserChoice();
    };

    const pickOwn = () => {
        setPick(own);
        input.current?.focus();
    };

    // Alt+Enter or Shift+Enter in the user's own box: a new line where the
    // cursor is (put in here, so every web engine does the same).
    const newLine = () => {
        const el = input.current;
        if (!el) return;
        el.setRangeText('\n', el.selectionStart, el.selectionEnd, 'end');
        setWords(el.value);
        setPick(own);
    };

    const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
        if (e.key === 'Enter') {
            e.preventDefault();
            if (!(e.altKey || e.shiftKey)) submit();
            else if (e.target === input.current) newLine();
            return;
        }
        if (e.target === input.current) return;     // typing in the own row
        if (e.key === ' ' && e.target instanceof HTMLElement && e.target.dataset.row) {
            e.preventDefault();
            setPick(Number(e.target.dataset.row));
            return;
        }
        const n = Number(e.key);
        if (n >= 1 && n <= own) {
            e.preventDefault();
            if (n === own) pickOwn();
            else setPick(n);
        }
    };

    return (
        <div className={'user-choice' + (closing ? ' closing' : '')} ref={box} tabIndex={-1}
             role="group" aria-label="The agent asks you" onKeyDown={onKey}>
            {choice.question && <div className="uc-question md" dangerouslySetInnerHTML={{ __html: choice.question }} />}
            <div className="uc-options" role="radiogroup" aria-label="Your answer">
                {choice.options.map((html, i) => (
                    <div key={i} className={'uc-option' + (pick === i + 1 ? ' selected' : '')}
                         role="radio" aria-checked={pick === i + 1} tabIndex={0} data-row={i + 1}
                         onClick={() => setPick(i + 1)}>
                        <span className="uc-num">{i + 1}</span>
                        <span className="uc-text md" dangerouslySetInnerHTML={{ __html: html }} />
                        {i === 0 && <span className="uc-tag">Recommended</span>}
                    </div>
                ))}
                <div className={'uc-option uc-own' + (pick === own ? ' selected' : '')}
                     role="radio" aria-checked={pick === own} onClick={pickOwn}>
                    <span className="uc-num">{own}</span>
                    <textarea ref={input} className="uc-input" rows={1} placeholder="Your opinion"
                              aria-label="Your opinion" value={words}
                              onFocus={() => setPick(own)}
                              onChange={(e) => { setWords(e.target.value); setPick(own); }} />
                </div>
            </div>
            <div className="uc-foot">
                <button type="button" className="uc-submit" disabled={!ready} onClick={submit}>Submit</button>
            </div>
        </div>
    );
}

// The strip the box is in, and the strip's row (the picker and the run's words).
function parts(el: HTMLElement) {
    const strip = el.closest<HTMLElement>('.agent-response-strip');
    const row = strip ? strip.querySelector<HTMLElement>(':scope > .pick-row') : null;
    return { strip, row };
}

// One height change of the slide, clipped while it runs. `hold` keeps the
// end (the box at 0 until it goes); otherwise the CSS takes over at the end.
function slide(el: HTMLElement, from: number, to: number, hold = false) {
    const still = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    return el.animate(
        [
            { height: from + 'px', opacity: from ? 1 : 0, overflow: 'hidden' },
            { height: to + 'px', opacity: to ? 1 : 0, overflow: 'hidden' },
        ],
        { duration: still ? 0 : TIME, easing: EASE, fill: hold ? 'forwards' : 'none' },
    );
}

// An option's words without its Markdown tags. DOMParser builds a document
// that runs nothing and loads nothing.
function plain(html: string) {
    return (new DOMParser().parseFromString(html, 'text/html').body.textContent || '').trim();
}
