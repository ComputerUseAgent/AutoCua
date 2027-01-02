// Voice mode's robot: two round black eyes painted on a white ball. They look
// around and feel something, and stay round at it: happy (bigger, with two
// small hops), curious (the head tilts, one eye bigger), surprised (wide open),
// shy (small, looking down).
// A look is worked out once, when it begins, as a short film of each eye, and
// the browser plays it beside the page (transform only): nothing is drawn or
// reckoned in between, so it glides on a slow or a busy computer too.
import { useLayoutEffect, useRef } from 'react';
import type { ReactNode } from 'react';

// The face at one moment: where it looks (right and down are plus) and its
// tilt, in radians, and the size of the left and the right eye.
type Face = [yaw: number, pitch: number, tilt: number, left: number, right: number];
const REST: Face = [0, 0, 0, 1, 1];

const any = (from: number, to: number) => from + Math.random() * (to - from);

// One feeling: the face, how long it stays (ms), its hops. `side` is where it
// looks: -1 left, 1 right.
const FEELINGS: ((side: number) => [face: Face, stay: number, hops?: number])[] = [
    () => [[any(-0.06, 0.06), -0.05, 0, 1.14, 1.14], any(1300, 1900), 2],                                                       // happy
    (side) => [[side * 0.27, -0.2, side * 0.16, side < 0 ? 0.9 : 1.18, side < 0 ? 1.18 : 0.9], any(1100, 1900)],             // curious
    () => [[0, -0.03, 0, 1.22, 1.22], any(700, 1100)],                                                                          // surprised
    (side) => [[side * 0.2, 0.27, side * 0.05, 0.84, 0.84], any(1000, 1600)],                                                  // shy
];

// One eye (side -1 left, 1 right) as a transform: a circle painted on the ball,
// seen from the front. It turns with the ball: in front it is round and
// biggest, towards the edge it curves away. Its box is drawn at its biggest
// (voice_mode.css), so it stays sharp.
function eye(side: number, [yaw, pitch, tilt, left, right]: Face) {
    const a = side * (0.43 + 0.14 * (left + right - 2)) + yaw;
    let [x, y, z] = [Math.sin(a), -0.07, Math.cos(a)];      // on the ball: to the right, down, to the front
    [y, z] = [y * Math.cos(pitch) + z * Math.sin(pitch), z * Math.cos(pitch) - y * Math.sin(pitch)];
    [x, y] = [x * Math.cos(tilt) - y * Math.sin(tilt), x * Math.sin(tilt) + y * Math.cos(tilt)];
    const size = (side < 0 ? left : right) * (0.8 + 0.23 * z) * 0.79;
    const away = size / (1 + z);
    return `matrix(${[size - away * x * x, -away * x * y, -away * x * y, size - away * y * y, 37 * x, 37 * y].map((v) => v.toFixed(4))})`;
}

// From 0 to 1 with no jolt at either end.
const soft = (t: number) => t * t * t * (t * (t * 6 - 15) + 10);

// `red`: the head's colour while it cannot hear yet. `onClick` makes it a button,
// `children` is what it says (voice_model.tsx).
export function VoiceFace({ red, onClick, children }: { red?: boolean; onClick?: () => void; children?: ReactNode }) {
    const head = useRef<HTMLButtonElement>(null);
    useLayoutEffect(() => {
        if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
        const eyes = [...head.current!.querySelectorAll<HTMLElement>('.voice-eye')];
        let face = REST;
        let side = 1;
        let feeling = -1;
        let around = 0;              // looks around left before the next feeling
        let film: Animation;
        const look = () => {
            const from = face;
            let [stay, hops] = [any(800, 1800), 0];
            side = Math.random() < 0.75 ? -side : side;      // mostly to the other side than before
            if (around-- > 0) face = [side * any(0.12, 0.33), any(-0.2, 0.17), 0, 1, 1];
            else {
                // First happy, then any but the one before.
                feeling = feeling < 0 ? 0 : (feeling + 1 + Math.floor(Math.random() * 3)) % 4;
                around = Math.random() < 0.6 ? 1 : 2;
                [face, stay, hops = 0] = FEELINGS[feeling](side);
            }
            const to = face;
            const [dx, dy] = [to[0] - from[0], to[1] - from[1]];
            const glide = 420 + 330 * Math.min(1, Math.hypot(dx, dy) / 0.6);
            const [swayX, swayY] = [any(-0.03, 0.03), any(-0.03, 0.03)];
            const at = (ms: number) => {
                const t = Math.min(1, ms / glide);
                const now = from.map((v, n) => v + (to[n] - v) * soft(t)) as Face;
                // On an arc, over the top, not on a straight line.
                const mid = 16 * (t * (1 - t)) ** 2;
                now[0] += 0.2 * Math.sign(dx) * dy * mid;
                now[1] -= 0.2 * Math.abs(dx) * mid;
                // There it is never quite still: a slow sway out and back, and the hops.
                const there = Math.max(0, ms - glide);
                const sway = Math.sin(Math.PI * there / stay) ** 2;
                now[0] += swayX * sway;
                now[1] += swayY * sway;
                if (there < hops * 460) now[1] -= 0.12 * Math.sin(Math.PI * there / 460) ** 2;
                return now;
            };
            const pictures = Math.ceil((glide + stay) / 25);
            eyes.forEach((part, i) => {
                const moves = Array.from({ length: pictures + 1 }, (_, n) => ({ transform: eye(i * 2 - 1, at((glide + stay) * n / pictures)) }));
                part.style.transform = moves[pictures].transform;      // where it is after the film
                film = part.animate(moves, glide + stay);
            });
            film!.onfinish = look;
        };
        look();
        return () => film.cancel();
    }, []);
    return (
        <button className={red ? 'voice-head red' : 'voice-head'} type="button" ref={head}
                disabled={!onClick} onClick={onClick} aria-hidden={!children}>
            {[-1, 1].map((side) => <div className="voice-eye" key={side} style={{ transform: eye(side, REST) }}></div>)}
            {children}
        </button>
    );
}
