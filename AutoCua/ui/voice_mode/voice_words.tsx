// The words voice mode hears (voice_ear.ts), just above the robot's head: one
// after the other from left to right, and on the next line when one is full. The
// newest lines are in view, the ones before go out at the top (voice_mode.css).
import { useLayoutEffect, useRef, useState } from 'react';
import { openEar } from './voice_ear.ts';

// A word, and what it waits before it comes (ms): words that were heard
// together still come one by one, all of them within a moment.
interface Word { text: string; wait: number }
const wait = (i: number, of: number) => i * Math.min(60, 360 / of);

const LINE = 27;      // a line's height (voice_mode.css)

const split = (text: string) => text.split(' ').filter(Boolean);

// It opens the microphone and closes it again. `voice`: how loud it is, for the
// glow (voice_glow.ts).
export function VoiceWords({ voice }: { voice: { current: () => number } }) {
    const [{ gone, words }, setText] = useState({ gone: 0, words: [] as Word[] });
    const [trouble, setTrouble] = useState('');
    const block = useRef<HTMLParagraphElement>(null);
    const was = useRef([0, 0]);

    useLayoutEffect(() => {
        const sure: string[] = [];
        let last = '';
        const ear = openEar(({ said, live }) => {
            if (!said && live === last) return;
            last = live;
            sure.push(...split(said));
            const all = [...sure, ...split(live)];
            // A word that changed changes where it stands, only a new one comes in.
            setText(({ gone, words }) => {
                const now = all.slice(gone);
                return { gone, words: now.map((text, i) => ({ text, wait: words[i]?.wait ?? wait(i - words.length, now.length - words.length) })) };
            });
        }, setTrouble);
        voice.current = ear.loudness;
        return () => {
            voice.current = () => 0;
            ear.close();
        };
    }, []);

    useLayoutEffect(() => {
        const text = block.current!;
        const [wide, high] = was.current;
        const [width, height] = was.current = [text.offsetWidth, text.offsetHeight];
        // The block stands in the middle: as it grows, by a word or a line, it
        // glides to its new place.
        const from = `translate(${(width - wide) / 2}px, ${height - high}px)`;
        if (wide && (width !== wide || height !== high)) {
            text.animate({ transform: [from, 'none'] }, { duration: 260, easing: 'ease-out', composite: 'add' });
        }
        // Lines long out of view go, whole ones, so the rest stays as it stands.
        if (height > 10 * LINE) {
            const spans = [...text.children] as HTMLElement[];
            const first = spans.findIndex((word) => word.offsetTop >= height - 5 * LINE);
            was.current[1] -= spans[first].offsetTop;
            setText(({ gone, words }) => ({ gone: gone + first, words: words.slice(first) }));
        }
    }, [words]);

    return (
        <div className="voice-words">
            <p ref={block}>
                {words.map(({ text, wait }, i) => <span key={gone + i} style={{ animationDelay: `${wait}ms` }}>{text + ' '}</span>)}
            </p>
            {trouble && <p className="voice-trouble">{trouble}</p>}
        </div>
    );
}
