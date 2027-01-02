// The bubble: what somebody says, in a small box with a V that points down at
// them. Put it into the one who speaks, anywhere on the page: it stands above
// the middle of that element, which only needs a position of its own
// (`position: relative`). bubble.css has the looks.
import type { ReactNode } from 'react';

export function Bubble({ children }: { children: ReactNode }) {
    return (
        <div className="bubble">
            {children}
            {/* The V: its filling, also over the box's line above it, and its line. */}
            <svg className="bubble-v" viewBox="0 0 36 17" aria-hidden="true">
                <path className="bubble-v-fill" d="M4 0H32V.8C29 1.2 27 2.2 25.4 4.6L20 14C19 15.8 17 15.8 16 14L10.6 4.6C9 2.2 7 1.2 4 .8Z" />
                <path className="bubble-v-line" d="M0 .5C7 .5 9 2.2 10.6 4.6L16 14C17 15.8 19 15.8 20 14L25.4 4.6C27 2.2 29 .5 36 .5" />
            </svg>
        </div>
    );
}
