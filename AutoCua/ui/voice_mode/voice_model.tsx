// Voice mode's model, what it hears with. It is no part of AutoCua: as long as
// it is not on this computer, the robot's head is red and a button, and its
// bubble (container/bubble) asks for the click. The click is the yes: AutoCua
// fetches it (/api/voice/model, utils/voice_model.rs), the bubble shows how far
// it is, and then the head turns white and it listens, at once.
import { useEffect, useState } from 'react';
import { Bubble } from '../container/bubble/bubble.tsx';

// Is it here, is it on its way, how many bytes came of how many, and why the
// last try failed.
export interface Model { here: boolean; loading: boolean; got: number; size: number; trouble: string }

// How it stands, and what fetches it. Asked when the page loads, so a click on
// the mic has the answer at once, again with every such click, and on and on
// while it comes.
export function useVoiceModel(on: boolean): [Model | undefined, () => void] {
    const [model, setModel] = useState<Model>();
    const ask = async (method: 'GET' | 'POST') => {
        const said = await fetch('/api/voice/model', { method }).then((answer) => answer.json()).catch(() => null);
        // No answer: it listens as if it were here, and says what is wrong
        // (voice_ear.ts).
        setModel(said?.here === false ? said : { here: true });
    };
    useEffect(() => { void ask('GET'); }, [on]);
    useEffect(() => {
        if (!on || !model?.loading) return;
        const next = setTimeout(ask, 200, 'GET');
        return () => clearTimeout(next);
    }, [on, model]);
    return [model, () => { void ask('POST'); }];
}

const mb = (bytes: number) => Math.round(bytes / 1e6);

export function VoiceModelBubble({ loading, got, size, trouble }: Model) {
    return (
        <Bubble>
            {loading ? 'Downloading' : trouble || 'Click me to download'}<br />
            {trouble ? 'Click me to try again' : 'voice understanding pack'}
            {loading && <>
                <div className="voice-model-bar"><div style={{ transform: `scaleX(${got / size})` }}></div></div>
                <small>{mb(got)} of {mb(size)} MB</small>
            </>}
        </Bubble>
    );
}
