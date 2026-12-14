// Big center container — the main container, always on: the frame around the
// zones, inside #mainGrid (ui/index.tsx), which also holds #chatScroll and,
// later, Coder's #cliContainer. It holds the Skills stage
// (skills/skills_stage.tsx), shown while the zone is .active: skills.js
// toggles that, and chat_input.js drops .active on a new run and on Stop. React leaves that alone: a re-render
// writes only props whose value changed, so as long as className is rendered
// with this same value, the class list they change stays theirs. Same markup
// as big_center_container.html was
// (container/big_center_container/big_center_container.css styles it).
// Fires 'bigcenter:ready' once the zone is in the DOM, before paint, as the
// old loader did right after inserting it.
import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { CSSProperties } from 'react';
import { createPortal } from 'react-dom';
import { BorderBeam } from 'border-beam';
import { SkillsStage } from '../../skills/skills_stage.tsx';

// Coder's terminal box (cli/cli_container/coder_card.js .cc-out, in #cliContainer
// beside this zone) has no border; opened in Manual (you type at its prompt:
// body.cli-typing) it shows whole, its border back and, inside it, the
// border-beam library's pulse-inner glow, mono, in its light theme for the white
// page (owner, 2026-12-14). The library draws on a box of its own, put in the
// terminal box and laid over its inside (coder_card.css .term-beam), so the
// terminal box stays the script's. It stays there once Manual closes, unseen when
// it has faded; the next Manual finds the box again (New chat makes a new one).
// A little darker than the library's light mono, which was too light to see
// on the white page (owner, 2026-12-14): its grey at brightness 0.85 (the
// light theme's is 1.3) and its layers 1.5 times as strong.
const TERM_DARKER = {
    '--beam-stroke-opacity': 1.5,
    '--beam-inner-opacity': 1.5,
    '--beam-bloom-opacity': 1.5,
} as CSSProperties;

function TermBeam() {
    const [box, setBox] = useState<HTMLElement | null>(null);
    const [on, setOn] = useState(false);
    const [corner, setCorner] = useState(0);
    useEffect(() => {
        const look = () => {
            const typing = document.body.classList.contains('cli-typing');
            if (typing) {
                // the box whose prompt has the focus: it is what opened Manual
                const at = document.activeElement;
                const host = (at && at.closest<HTMLElement>('#cliContainer .cc-out'))
                    || document.querySelector<HTMLElement>('#cliContainer .coder-card.has-head .cc-out');
                if (host) {
                    setBox(host);
                    // its inside's corner: its own, less its 1px border
                    setCorner(Math.max(0, parseFloat(getComputedStyle(host).borderTopLeftRadius) - 1) || 0);
                }
            }
            setOn(typing);
        };
        look();
        const seen = new MutationObserver(look);
        seen.observe(document.body, { attributes: true, attributeFilter: ['class'] });
        window.addEventListener('resize', look);       // the corner follows the window's width
        return () => {
            seen.disconnect();
            window.removeEventListener('resize', look);
        };
    }, []);
    if (!box) return null;
    return createPortal(
        <BorderBeam className="term-beam" size="pulse-inner" colorVariant="mono" theme="light"
                    brightness={0.85} style={TERM_DARKER} borderRadius={corner} active={on}>
            {null}
        </BorderBeam>,
        box,
    );
}

export function BigCenterContainer() {
    const zone = useRef<HTMLDivElement>(null);

    useLayoutEffect(() => {
        if (zone.current) document.dispatchEvent(new CustomEvent('bigcenter:ready'));
    }, []);

    return (
        <div className="container-zone big-center-zone" id="zoneBigCenter" aria-label="Big center" ref={zone}>
            <SkillsStage />
            <TermBeam />
        </div>
    );
}
