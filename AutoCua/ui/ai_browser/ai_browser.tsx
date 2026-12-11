// AI Browser button: in the left bar footer (left_bar/left_bar.tsx), beside
// the Settings cog and the GitHub button. Styled by ai_browser.css; hovering
// it says "Pair your browser". A click makes the AI Browser app
// (ui/service.py /api/ai-browser, AutoCua/ai_browser): an app of the
// system's own, in the Dock on macOS, that opens Chrome with the AutoCua
// extension and runs AutoCua behind it with no window. The button says
// "Added" for a moment once it is made, or "Failed" with why in its tooltip.
import { useEffect, useRef, useState } from 'react';

type Made = 'idle' | 'busy' | 'added' | 'failed';

const SHOWN_MS = 2000;

export function AiBrowserButton() {
    const [made, setMade] = useState<Made>('idle');
    const [why, setWhy] = useState('');
    const timer = useRef<number | undefined>(undefined);
    useEffect(() => () => window.clearTimeout(timer.current), []);

    const make = () => {
        if (made === 'busy') return;
        window.clearTimeout(timer.current);
        setMade('busy');
        fetch('/api/ai-browser', { method: 'POST' })
            .then((r) => r.json().then((body) => {
                if (!r.ok) throw new Error(body.error || `HTTP ${r.status}`);
            }))
            .then(() => setMade('added'))
            .catch((err) => {
                setWhy(String(err?.message || err));
                setMade('failed');
            })
            .finally(() => {
                timer.current = window.setTimeout(() => setMade('idle'), SHOWN_MS);
            });
    };

    const label = made === 'added' ? 'Added' : made === 'failed' ? 'Failed' : 'AI Browser';
    const title = made === 'failed' ? why : 'Pair your browser';
    return (
        <button className="ai-browser-btn" id="aiBrowserBtn" type="button" title={title}
                aria-busy={made === 'busy'} onClick={make}>{label}</button>
    );
}
