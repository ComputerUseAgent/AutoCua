// Voice mode's ear: the microphone, open only while voice mode is. Its sound
// goes piece by piece to AutoCua on this computer (/api/voice/hear,
// AutoCua/voice_to_text), and the words come back. No sound is kept.

// What was heard: `said`, the words that are final since the answer before, and
// `live`, the ones after them, which may still change.
export interface Heard { said: string; live: string }

// The bare sound: the model was taught on it, and the browser's own clean-up
// (echo, noise, loudness) only takes some of it away.
const BARE = { echoCancellation: false, noiseSuppression: false, autoGainControl: false };

// Runs where the sound does, beside the page: the microphone's rate down to the
// model's, 16 000 samples a second (each the mean of those it stands for), as
// 16 bit, a tenth of a second at a time.
const PIECES = `registerProcessor('pieces', class extends AudioWorkletProcessor {
    constructor() {
        super();
        this.piece = new Int16Array(1600);
        this.filled = this.sum = this.has = 0;
    }
    process([[sound = []]]) {
        const step = sampleRate / 16000;
        for (const v of sound) {
            let left = 1;
            while (this.has + left >= step) {
                const part = step - this.has;
                this.piece[this.filled++] = 32767 * Math.max(-1, Math.min(1, (this.sum + v * part) / step));
                if (this.filled === 1600) { this.port.postMessage(this.piece); this.filled = 0; }
                left -= part;
                this.sum = this.has = 0;
            }
            this.sum += v * left;
            this.has += left;
        }
        return true;
    }
});`;

// Opens it. `onHeard` gets the words, `onTrouble` why there are none ('' when
// that is over). `loudness` says how loud it is right now, 0 to 1.
export function openEar(onHeard: (heard: Heard) => void, onTrouble: (why: string) => void) {
    const voice = `id=${Math.random()}`;
    const wave = new Float32Array(1024);
    let microphone: MediaStream | undefined;
    let context: AudioContext | undefined;
    let meter: AnalyserNode | undefined;
    let pieces: AudioWorkletNode | undefined;
    let waiting: Int16Array[] = [];
    let [asking, closed, silent, loudest] = [false, false, 0, 0];

    const over = () => { fetch(`/api/voice/stop?${voice}`, { method: 'POST' }).catch(() => {}); };
    const release = () => microphone?.getTracks().forEach((track) => track.stop());
    const close = () => {
        if (closed) return;
        closed = true;
        release();
        void context?.close();
        if (!asking) over();
    };
    const fail = (why: string) => {
        if (closed) return;
        close();
        onTrouble(why);
    };
    const lost = (why: DOMException) => fail(
        why.name === 'NotAllowedError' ? 'The microphone is not allowed. Allow it in the system settings, under Privacy and Microphone.'
            : why.name === 'NotFoundError' ? 'No microphone found.'
            : why.name === 'TypeError' ? 'This window cannot use the microphone.'
            : `The microphone does not work (${why.message}).`);

    // One question at a time: what comes meanwhile goes with the next one, so a
    // slow computer gets fewer and longer pieces.
    const ask = async () => {
        if (asking || closed || !waiting.length) return;
        asking = true;
        const body = new Blob(waiting as BlobPart[]);
        waiting = [];
        try {
            const heard = await (await fetch(`/api/voice/hear?${voice}`, { method: 'POST', body })).json();
            if (typeof heard.live !== 'string') fail(heard.error);
            else if (!closed) onHeard(heard);
        } catch {
            fail('AutoCua does not answer.');
        }
        asking = false;
        if (closed) over();
        else void ask();
    };

    const take = ({ data }: MessageEvent<Int16Array>) => {
        if (closed) return;
        // Not a sound for 2 s, not even a room's: some microphones give one only
        // with the browser's clean-up. Still none: it says so.
        if (data.some((v) => Math.abs(v) > 3)) {
            if (silent >= 40) onTrouble('');
            silent = -Infinity;
        } else if (++silent === 20) void open(true);
        else if (silent === 40) onTrouble('No sound comes from the microphone.');
        waiting.push(data);
        void ask();
    };

    // The microphone first: the rest before it would hold up the whole page
    // while the computer's sound starts (40 ms and more), in the middle of the
    // click.
    const open = async (audio: MediaTrackConstraints | true) => {
        try {
            release();
            microphone = await navigator.mediaDevices.getUserMedia({ audio });
            if (closed) return release();
            if (!context) {
                context = new AudioContext();
                meter = new AnalyserNode(context, { fftSize: 1024 });
                const code = URL.createObjectURL(new Blob([PIECES], { type: 'text/javascript' }));
                await context.audioWorklet.addModule(code);
                URL.revokeObjectURL(code);
                pieces = new AudioWorkletNode(context, 'pieces', { numberOfOutputs: 0, channelCount: 1, channelCountMode: 'explicit' });
                pieces.port.onmessage = take;
            }
            const sound = context.createMediaStreamSource(microphone);
            sound.connect(meter!);
            sound.connect(pieces!);
            // Unplugged: the one the system takes next.
            microphone.getTracks()[0].onended = () => { void open(audio); };
            await context.resume();
        } catch (why) {
            lost(why as DOMException);
        }
    };
    void open(BARE);

    return {
        close,
        // Against the loudest of the last seconds: a quiet microphone and a loud
        // one move the glow alike.
        loudness: () => {
            if (!meter) return 0;
            meter.getFloatTimeDomainData(wave);
            const loud = Math.sqrt(wave.reduce((sum, v) => sum + v * v, 0) / wave.length);
            loudest = Math.max(loud, loudest * 0.995, 0.035);
            return 0.55 * loud / loudest;
        },
    };
}
