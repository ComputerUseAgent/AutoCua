// The intro splash: #splashOverlay with the AutoCua team's entrance, played
// as a video (intro_animation.mp4 beside this file) since 2026-12-13. Until
// then the page drew it live (the bots, the words and every move, in this
// file and intro_animation.css); the video is that same intro, recorded frame
// by frame, so it plays the same on every machine and a busy app starting up
// cannot make it stutter (the live one did). Its CSS is intro_animation.css
// beside this file (what the video shows is written out at the top of it).
// When the video ends (on white: the team and "AutoCua" fade out inside it),
// the intro posts 'splashDone' to this window; script.js listens there, fades
// the overlay over 0.9 s, which brings the app in, and takes the overlay out
// of the page itself (the toast waits for that, showToast).
import { useLayoutEffect, useRef } from 'react';

export function IntroAnimation() {
    const overlay = useRef<HTMLDivElement>(null);

    // Before paint, so the video starts loading with the page.
    useLayoutEffect(() => {
        if (overlay.current) startIntro(overlay.current);
    }, []);

    return (
        <div id="splashOverlay" className="splash-overlay" ref={overlay}>
            <video className="splash-video" src="intro_animation.mp4" muted playsInline preload="auto"
                   aria-label="AutoCua: Automatic Computer use agent" />
        </div>
    );
}

export function startIntro(root: HTMLElement): void {
    const reduced = !!(window.matchMedia &&
        window.matchMedia('(prefers-reduced-motion: reduce)').matches);

    // script.js fades .splash-overlay over 0.9s from this message. Posted once.
    // Its listener comes with DOMContentLoaded; the intro starts while the
    // page still parses, so a hand-off due before then waits for it, or the
    // message would be lost.
    let handed = false;
    function handOff(): void {
        if (handed) return;
        handed = true;
        const post = function (): void { window.postMessage('splashDone', '*'); };
        if (document.readyState === 'loading') {
            document.addEventListener('DOMContentLoaded', function () { setTimeout(post, 0); });
        } else {
            post();
        }
    }

    const START_MAX = 3000;   // the longest wait for the video to start, ms
    const STILL_AT = 5.6;     // s into the video: the lineup under "AutoCua", before the fade
    const STILL_HOLD = 600;   // reduced motion: how long that still shows, ms

    const video = root.querySelector('video');
    if (!video) { handOff(); return; }

    // Whatever happens below, the app is never left under the splash: a video
    // that does not start in time, fails to load or cannot play (no decoder
    // for it) hands off at once, without the intro.
    let watchdog = setTimeout(handOff, START_MAX);
    function done(): void {
        clearTimeout(watchdog);
        handOff();
    }
    video.addEventListener('error', done);
    video.addEventListener('ended', done);

    // React sets `muted` as a property only; muted is what lets it play on
    // its own (no click) in every engine the app runs in.
    video.muted = true;
    video.defaultMuted = true;

    if (reduced) {
        // No motion: the lineup under "AutoCua", still, then the hand-off.
        const still = function (): void {
            video.addEventListener('seeked', function () {
                clearTimeout(watchdog);
                watchdog = setTimeout(handOff, STILL_HOLD);
            }, { once: true });
            video.currentTime = STILL_AT;
        };
        if (video.readyState >= 1) still();
        else video.addEventListener('loadedmetadata', still, { once: true });
        return;
    }

    // Playing: the watchdog waits for its end instead, with a margin (again
    // from where it is if it ever stalls and plays on).
    video.addEventListener('playing', function () {
        clearTimeout(watchdog);
        const left = isFinite(video.duration) ? video.duration - video.currentTime : 7;
        watchdog = setTimeout(handOff, left * 1000 + 1500);
    });
    // It starts once it can play to its end without waiting for data: the
    // page loads all its other files at the same moment, and a start before
    // that made it wait twice in its first half second. Its first frames
    // are white, so the wait is not seen.
    const start = function (): void {
        clearTimeout(watchdog);
        watchdog = setTimeout(handOff, 1500);   // and it must be playing soon after
        const playing = video.play();
        if (playing) playing.catch(done);
    };
    if (video.readyState >= HTMLMediaElement.HAVE_ENOUGH_DATA) start();
    else video.addEventListener('canplaythrough', start, { once: true });
}
