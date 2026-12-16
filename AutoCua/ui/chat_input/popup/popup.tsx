// The pop-up in the strip above the chat box: the agent asks, the user
// answers. chat_input.tsx mounts it in the strip (#agentResponseStrip): when a
// question comes, the strip slides up and holds it in place of its row
// (Headful / Headless and the run's words go meanwhile), and once it is
// answered the strip slides back down to that row. One surface, no line
// between. Two kinds share one frame and one look (popup.css):
//   - A choice, the browser agent's user_choice tool: the question on top as
//     the heading, each option in a thin rounded box (its number, its words,
//     Recommended on the first, the one the agent recommends), one more box
//     where the user writes their own answer ("Your opinion", up to three
//     lines), and Submit in the middle under them.
//   - An approval, Computer use's request_access on the Mac's Agent screen
//     (mac/controller/view.py): the agent's reason on top as the heading, the
//     command in a very light grey box in the middle (no shimmer), with
//     border-beam's pulse-inner glow, sunset, inside it under the text (owner,
//     2026-12-14), and under it Yes on the left and No on the right. A click
//     is the answer: there is no Submit. The glow keeps sunset's own colours
//     (staticColors): by itself a pulse glow turns its hue the whole way
//     round, green and blue too.
// The question goes up to the ask container above the tool box
// (container/ask/ask.tsx) only with its answer.
//
// The agent's side (ui/service.py ask_in_page, a run from the app) calls:
//   window.showUserChoice({question, options, approve, command}): show it.
//     `question` and each option are HTML that ui/markdown.py made from the
//     agent's Markdown (render for the question, render_inline for an
//     option), escaped there, so they go in as they are and the shared .md
//     styles draw them. An empty option is left out, and at most three are
//     shown. `approve` makes it an approval, with `command` as plain text.
//     ask_user sends no options, and so does request_access with no command
//     (a question): this box does not show, the question goes in
//     the ask container at once, the chat box opens as when the run is done
//     (chat_input.js chatAnswerOpen), and what the user sends there is the
//     answer (window.sendUserAnswer).
//   window.hideUserChoice(): slide it away without an answer (the run ended,
//     chat_input.js restoreIdle). The question goes to the ask container with
//     no answer, as the saved chat shows it.
// An answer sends {pick, text} to /api/user-answer, where the run waits, puts
// the question and the answer under it in the ask container, fires
// 'userchoice:submit' on document with {pick, text}, then the strip slides
// back down: pick is the row's number (Yes is 1, No 2), text the option's
// words, or what the user wrote when pick is the row after the options.
// A question its run left waiting, asked again in a reopened chat (`saved`,
// chat_input.js chatAskSaved): no run waits on it, so the answer's words are
// the chat's next request (window.chatSendSaved), and the question goes up to
// the ask container unanswered, as the chat keeps it.
//
// Keys, in a choice, while the box has the focus (it takes it when it shows):
// a row's number picks it (the last one puts the cursor in its box), Enter
// submits, Alt+Enter (or Shift+Enter) starts a new line in the user's own
// answer. An approval has no keys of its own, so a stray key never runs a
// command: a click, or Enter or Space on a button reached with Tab.
import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react';
import type { KeyboardEvent } from 'react';
import { flushSync } from 'react-dom';
import { BorderBeam } from 'border-beam';
import { askAdd, askAnswer } from '../../container/ask/ask.tsx';

// saved: a question its run left waiting, asked again in a reopened chat
// (chat.js): no run waits on it, the answer is the chat's next request.
type Choice = { question: string; options: string[]; saved?: boolean; approve?: boolean; command?: string };
type Shown = { question: string; options: string[]; approve: boolean; command: string; saved: boolean; seq: number };
type State = { choice: Shown | null; closing: boolean };

declare global {
    interface Window {
        showUserChoice: (choice: Choice) => void;
        hideUserChoice: () => void;
        chatAnswerOpen?: (saved?: boolean) => void;
        chatSendSaved?: (text: string, approved?: string) => boolean;
        sendUserAnswer: (text: string) => void;
        questionWaiting: () => boolean;
        stripSpeed: () => number;
    }
}

// The slide: the composer's own curve (chat_input.css), at the strip's one
// speed (below), the way up and the way down. Almost at once: the box moving
// moves the chat and the big Agent screen (live_view.js) with it, the
// question comes into the chat and the chat goes down, all at once, and over
// a longer slide they showed jittery, fighting. What comes into the ask
// container with it comes as quickly.
const EASE = 'cubic-bezier(0.25, 0.8, 0.25, 1)';
// The strip's one speed, in ms: --strip-speed (chat_input.css), read where it
// is written, each time it is needed. The strip is one panel, so nothing in
// it keeps a time of its own: the picker and the change to "Agent running…"
// take it in the CSS, this pop-up here, and Done and Take back
// (container/screen/live_view.js) and the picker's script ask
// window.stripSpeed. Nothing with movement turned off in the system.
const speed = () => {
    const said = getComputedStyle(document.documentElement).getPropertyValue('--strip-speed').trim();
    const n = parseFloat(said);
    return isFinite(n) && n > 0 ? (said.endsWith('ms') ? n : n * 1000) : 0;
};
window.stripSpeed = speed;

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
// there with its answer, or alone when the box goes without one. An
// approval's command goes with it, under its reason.
let held = '';
const release = (time?: number) => {
    if (held) askAdd(held, time);
    held = '';
};

window.showUserChoice = (choice) => {
    waiting = !choice?.saved;
    const question = String(choice?.question ?? '');
    const options = (Array.isArray(choice?.options) ? choice.options : [])
        .map((o) => String(o ?? ''))
        .filter((o) => o.trim() !== '')
        .slice(0, 3);
    const approve = !!choice?.approve;
    const command = approve ? String(choice?.command ?? '') : '';
    release();
    // ask_user: answered in the chat box, the question above meanwhile.
    if (!options.length && window.chatAnswerOpen) {
        if (question.trim() !== '') askAdd(question);
        window.chatAnswerOpen(!!choice?.saved);
        return;
    }
    const heading = question.trim() !== '' ? question : '';
    held = heading + (command ? `<pre><code>${escapeHtml(command)}</code></pre>` : '');
    set({ choice: { question: heading, options, approve, command, saved: !!choice?.saved, seq: ++seq }, closing: false });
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
    // At once: a turn moved up right after takes the question along
    // (chat_input.js beginRun, a saved question's answer sent).
    flushSync(() => release(speed()));
    if (state.choice && !state.closing) set({ choice: state.choice, closing: true });
};
// The slide down is over: the box goes, unless another question came meanwhile.
const gone = (n: number) => {
    if (state.choice && state.choice.seq === n) set({ choice: null, closing: false });
};

export function Popup() {
    const { choice, closing } = useSyncExternalStore(subscribe, () => state);
    return choice ? <PopupBox key={choice.seq} choice={choice} closing={closing} /> : null;
}

function PopupBox({ choice, closing }: { choice: Shown; closing: boolean }) {
    const own = choice.options.length + 1;      // a choice: the user's own row comes last
    const [pick, setPick] = useState(0);        // 0: nothing picked yet
    const [words, setWords] = useState('');
    const box = useRef<HTMLDivElement>(null);
    const input = useRef<HTMLTextAreaElement>(null);
    // An approval's glow comes once the box is up, and fades in from there:
    // mounted with the box, its start (the library's styles) cost the slide
    // up a few frames on a slow machine. Answered before that, it never
    // comes: the box is already sliding away.
    const [glow, setGlow] = useState(false);
    useEffect(() => {
        if (!choice.approve || closing || glow) return;
        const t = window.setTimeout(() => setGlow(true), speed());
        return () => window.clearTimeout(t);
    }, [closing]);

    // The user's own box grows with its lines, up to three (popup.css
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
            strip.classList.add('asking');      // the row folded (popup.css)
        }
        slide(el, 0, el.getBoundingClientRect().height);
        if (row) slide(row, rowH, 0);
        el.focus({ preventScroll: true });
    }, []);

    // Down, as quickly: the box closes while the row comes back, then it goes.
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

    // An answer, of either kind: to the waiting run, up to the ask container
    // under its question, and the box slides away. A saved question's: the
    // chat's next request, an approval's Yes with its command; chat_input.js
    // then slides the box away (beginRun), or leaves it when it cannot send.
    const send = (n: number, text: string, shown: { html?: string; text?: string }) => {
        if (closing) return;
        if (choice.saved) {
            if (window.chatSendSaved) window.chatSendSaved(text, choice.approve && n === 1 ? choice.command : '');
            return;
        }
        post(n, text);
        release(speed());
        askAnswer(shown, speed());
        document.dispatchEvent(new CustomEvent('userchoice:submit', { detail: { pick: n, text } }));
        window.hideUserChoice();
    };

    const heading = choice.question
        && <div className="popup-heading md" dangerouslySetInnerHTML={{ __html: choice.question }} />;

    // An approval: the command, then Yes on the left and No on the right.
    if (choice.approve) {
        const yes = choice.options[0] ?? 'Yes';
        const no = choice.options[1] ?? 'No';
        return (
            <div className={'popup approve' + (closing ? ' closing' : '')} ref={box} tabIndex={-1}
                 role="group" aria-label="The agent asks you">
                {heading}
                <div className="popup-box popup-command">
                    {glow && (
                        <BorderBeam className="popup-command-beam" size="pulse-inner" colorVariant="sunset"
                                    theme="light" staticColors borderRadius={10}>
                            {null}
                        </BorderBeam>
                    )}
                    <div className="popup-command-text">
                        <code>{choice.command}</code>
                    </div>
                </div>
                <div className="popup-answers">
                    <button type="button" className="popup-button popup-yes"
                            onClick={() => send(1, plain(yes), { html: yes })}
                            dangerouslySetInnerHTML={{ __html: yes }} />
                    <button type="button" className="popup-button popup-no"
                            onClick={() => send(2, plain(no), { html: no })}
                            dangerouslySetInnerHTML={{ __html: no }} />
                </div>
            </div>
        );
    }

    // A choice: the options, the user's own row, Submit.
    const ready = pick > 0 && (pick !== own || words.trim() !== '');

    const submit = () => {
        if (!ready) return;
        if (pick === own) send(own, words.trim(), { text: words.trim() });
        else send(pick, plain(choice.options[pick - 1]), { html: choice.options[pick - 1] });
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
        <div className={'popup' + (closing ? ' closing' : '')} ref={box} tabIndex={-1}
             role="group" aria-label="The agent asks you" onKeyDown={onKey}>
            {heading}
            <div className="popup-options" role="radiogroup" aria-label="Your answer">
                {choice.options.map((html, i) => (
                    <div key={i} className={'popup-box popup-option' + (pick === i + 1 ? ' selected' : '')}
                         role="radio" aria-checked={pick === i + 1} tabIndex={0} data-row={i + 1}
                         onClick={() => setPick(i + 1)}>
                        <span className="popup-num">{i + 1}</span>
                        <span className="popup-text md" dangerouslySetInnerHTML={{ __html: html }} />
                        {i === 0 && <span className="popup-tag">Recommended</span>}
                    </div>
                ))}
                <div className={'popup-box popup-option popup-own' + (pick === own ? ' selected' : '')}
                     role="radio" aria-checked={pick === own} onClick={pickOwn}>
                    <span className="popup-num">{own}</span>
                    <textarea ref={input} className="popup-input" rows={1} placeholder="Your opinion"
                              aria-label="Your opinion" value={words}
                              onFocus={() => setPick(own)}
                              onChange={(e) => { setWords(e.target.value); setPick(own); }} />
                </div>
            </div>
            <div className="popup-foot">
                <button type="button" className="popup-button popup-submit" disabled={!ready} onClick={submit}>Submit</button>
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

// One height change of the slide, clipped while it runs, at the strip's one
// speed. `hold` keeps the end (the box at 0 until it goes); otherwise the CSS
// takes over at the end.
function slide(el: HTMLElement, from: number, to: number, hold = false) {
    return el.animate(
        [
            { height: from + 'px', opacity: from ? 1 : 0, overflow: 'hidden' },
            { height: to + 'px', opacity: to ? 1 : 0, overflow: 'hidden' },
        ],
        { duration: speed(), easing: EASE, fill: hold ? 'forwards' : 'none' },
    );
}

// An option's words without its Markdown tags. DOMParser builds a document
// that runs nothing and loads nothing.
function plain(html: string) {
    return (new DOMParser().parseFromString(html, 'text/html').body.textContent || '').trim();
}

// Plain text as HTML that shows it as it is: an approval's command, for the
// ask container.
function escapeHtml(text: string) {
    return text.replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c] as string);
}
