// Voice mode's light, "Listening": the colours that rise from the bottom edge
// with the voice, and the bright band bent over them. It is the owner's Voice
// page (voice-glow 0.5.0, MIT, (c) Jakub Antalik: its phone, 300 x 440 px, as
// that page has it set), drawn again: every number below is that page's. The
// library draws it in five filtered layers as big as the window, 60 times a
// second, which keeps a graphics chip busy on its own; here it is one small
// canvas, drawn in one go and stretched over the window (voice_mode.css).

// The seven colours: where each stands from the middle (px), its width and
// height, the part of the voice it follows (low, mid, high).
const LOBES = [
    [0, 74, 46, 0], [-36, 54, 40, 1], [36, 54, 40, 1], [-72, 48, 32, 2],
    [72, 48, 32, 2], [-108, 42, 26, 1], [108, 42, 26, 1],
];
const COLORS = [
    255, 70, 120, 60, 190, 255, 175, 70, 255, 60, 220, 130,
    255, 150, 40, 90, 100, 255, 40, 200, 190,
].map((c) => c / 255);
const GAP = 1.6875;                 // the lobes' distance, times the one above
const RING = 36 * 7 * GAP;          // they travel to the right and come in again on the left

// One moment of it: how wide and high the light is, how far the band is lifted
// (px), how bright, the voice's level, the hue's turn (degrees), the clock (s),
// and each lobe's place and strength.
interface Moment {
    w: number; h: number; lift: number; glow: number; level: number; hue: number; time: number;
    lobes: number[][];
}

const VERTEX = `
attribute vec2 p;
varying vec2 at;
void main() { at = (p + 1.) * vec2(150., 220.); gl_Position = vec4(p, 0., 1.); }`;

const FRAGMENT = `
precision highp float;
varying vec2 at;                    // px from the bottom left corner
uniform vec3 color[7];
uniform vec3 lobe[7];               // its middle from the left, its half width and height
uniform float w, h, lift, glow, level, time;
uniform mat3 hue;

// How much of a soft edge is passed, t in sigmas.
float soft(float t) { return 1. / (1. + exp(-1.702 * t)); }
vec4 over(vec4 a, vec4 b) { return a + b * (1. - a.a); }

// hue-rotate() brightness(1.2) saturate(1.5)
vec4 tone(vec4 c) {
    vec3 p = clamp(hue * (c.rgb / max(c.a, .0001)), 0., 1.);
    p = min(p * 1.2, 1.);
    p = clamp(mix(vec3(dot(p, vec3(.213, .715, .072))), p, 1.5), 0., 1.);
    return vec4(p, 1.) * c.a;
}

// The colours, each a soft half ellipse on the bottom edge.
vec4 light(vec2 q, vec2 size, float alpha, float blur) {
    vec4 sum = vec4(0.);
    for (int i = 6; i >= 0; i--) {
        vec2 r = max(lobe[i].yz * size, .01);
        vec2 e = vec2(q.x - lobe[i].x, q.y) / r;
        float t = length(e), a = max(0., 1. - t);
        if (blur > 0.) {
            float edge = blur * length(e / r) / max(t, .001);
            float u = 1. - length(vec3(e, .886 * blur * length(1. / r)));
            a = u * soft(u / edge) + .399 * edge * exp(-.5 * u * u / (edge * edge));
        }
        a *= alpha;
        sum = over(vec4(color[i], 1.) * a, sum);
    }
    return sum;
}

// The band's height over the bottom edge: a bell, its ends rising again in the corners.
float line(float x) {
    float e = x - 150., side = e < 0. ? .792 : 1.008;
    float foot = exp(-pow(1. / side, 1.55));
    float bell = max(0., (exp(-pow(abs(e) / (265.625 * w * side), 1.55)) - foot) / (1. - foot));
    float tail = .62 * pow(clamp((abs(e) - 74.55) / 102.95, 0., 1.), 2.7);
    return min(360.8, (96. * h + lift) * .35) * (bell + tail) - 62.5;
}

// One colour of the band: four blurred strokes, one in the other, d px off its middle.
float stroke(float d, float half_, float blur) { return soft((half_ - d) / blur) - soft((-half_ - d) / blur); }
vec4 ribbon(vec3 c, float d, float thick, float a) {
    float left = (1. - a * .16 * stroke(d, thick * .5, 5.25)) * (1. - a * .2 * stroke(d, thick * .36, 5.25))
               * (1. - a * .26 * stroke(d, thick * .23, 5.25)) * (1. - a * .34 * stroke(d, thick * .11, 5.25));
    return vec4(c, 1.) * (1. - left);
}

float slope(vec2 c, vec2 d) {
    float a = 6.2832 * fract(sin(dot(c, vec2(127.1, 311.7))) * 43758.5453);
    return dot(vec2(cos(a), sin(a)), d);
}
float noise(vec2 p) {
    vec2 c = floor(p), f = p - c, s = f * f * (3. - 2. * f), o = vec2(1., 0.);
    return mix(mix(slope(c, f), slope(c + o.xy, f - o.xy), s.x),
               mix(slope(c + o.yx, f - o.yx), slope(c + o.xx, f - o.xx), s.x), s.y);
}

void main() {
    float y = line(at.x), up = lift / 87.5;
    // Under the band the light is bent sideways, by a slowly drifting noise.
    vec2 q = at;
    if (at.y < y) {
        vec2 n = (vec2(at.x, 440. - at.y) * .5 - vec2(10. * sin(time * .9), 5. * sin(time * .6 + 1.3))) * vec2(.0192, .08);
        q.x = clamp(q.x + 93. * (.15 + .85 * up) * (noise(n) + .5 * noise(n * 2.)), 0., 300.);
    }
    // What of a blurred light is left at the bottom and the sides.
    vec3 d = vec3(q.y, q.x, 300. - q.x);

    // The light along the edges.
    vec3 k = vec3(soft((d.x - 1.) / 5.625), soft((d.y - 1.) / 5.625), soft((d.z - 1.) / 5.625));
    vec4 part = tone(over(vec4(.1 * (1. - k.x * k.y * k.z)), light(q, vec2(.9962, 1.8191), .46, 0.)));
    float t = length(vec2((at.x - 150.) / (265.625 * w), at.y / (96. * h + lift)));
    float m = t < .45 ? 1. - t / .9 : t < .85 ? .725 - t * .5 : max(0., 2. - 2. * t);
    vec2 e = max(vec2(0.), 1. - vec2(at.y, min(at.x, 300. - at.x)) / 35.);
    vec4 c = part * m * (e.x + e.y * (1. - e.x)) * min(1., glow * .47);

    // The thin bright line on the bottom edge.
    float r = length(vec2((at.x - 150.) / w, (at.y + 2.) / h)) / 37.5;
    part = over(vec4(r < .3 ? .45 - r * 1.0333 : max(0., .4 * (.65 - r))), light(at + vec2(0., 2.), vec2(1.1069, 2.0213), 1., 0.));
    m = t < .45 ? 1. - t / .9 : max(0., (1. - t) / 1.1);
    c = over(tone(part) * m * min(1., glow * 1.16) * clamp(1.5 - at.y, 0., 1.), c);

    // The high, blurred light.
    k = vec3(soft(d.x / 12.5), soft(d.y / 12.5), soft(d.z / 12.5));
    t = length(vec2((at.x - 150.) / (312.5 * w), at.y / (195. * h + lift)));
    m = t < .35 ? 1. - t / .7 : max(0., (1. - t) / 1.3);
    c = over(tone(light(q, vec2(1.306, 3.1106), .9, 12.5)) * k.x * k.y * k.z * m * min(1., glow * .89), c);

    // The band: a white halo, then red, green, blue and white, apart by the voice.
    float a = .42 * min(1., 1.08 * up), thick = 42. * (1. + .35 * level), split = .89 * (.35 + .65 * level);
    float tilt = (line(at.x + 1.) - line(at.x - 1.)) * .5, flat_ = 1. / sqrt(1. + tilt * tilt);
    vec2 o = vec2(5. * split, 5. + 15. * split);
    #define OFF(s) (at.y - y + s * (tilt * o.x - o.y)) * flat_
    vec4 b = vec4(a * .3 * stroke(OFF(0.), thick * 1.1, 15.75));
    b = over(ribbon(vec3(1., .2745, .3137), OFF(1.), thick, a), b);
    b = over(ribbon(vec3(.3529, 1., .5882), OFF(.35), thick, a * .55), b);
    b = over(ribbon(vec3(.3137, .549, 1.), OFF(-1.), thick, a), b);
    b = over(ribbon(vec3(1.), OFF(0.), thick, a * .9), b);
    c = over(tone(b), c);
    // Half a shade of grain: no stripes in the dark, soft colours.
    gl_FragColor = c + (fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453) - .5) / 255.;
}`;

// Draws one moment; null where there is no WebGL (then the page is only dark).
// The program is built beside the page, which never waits for it (Windows can
// take a while): till it is there, nothing is drawn.
function painter(canvas: HTMLCanvasElement): ((m: Moment) => void) | null {
    const gl = canvas.getContext('webgl', { antialias: false, depth: false });
    if (!gl) return null;
    const program = gl.createProgram()!;
    for (const [kind, text] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]] as const) {
        const shader = gl.createShader(kind)!;
        gl.shaderSource(shader, text);
        gl.compileShader(shader);
        gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    const aside = gl.getExtension('KHR_parallel_shader_compile');
    const set = (name: string) => gl.getUniformLocation(program, name);
    let places: Record<string, WebGLUniformLocation | null> | undefined;
    return (m) => {
        if (!places) {
            if (aside && !gl.getProgramParameter(program, aside.COMPLETION_STATUS_KHR)) return;
            gl.useProgram(program);
            gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
            gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);   // one triangle over all of it
            gl.enableVertexAttribArray(0);
            gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
            gl.uniform3fv(set('color'), COLORS);
            places = Object.fromEntries(['w', 'h', 'lift', 'glow', 'level', 'time', 'lobe', 'hue'].map((n) => [n, set(n)]));
        }
        for (const n of ['w', 'h', 'lift', 'glow', 'level', 'time'] as const) gl.uniform1f(places[n], m[n]);
        gl.uniform3fv(places.lobe, m.lobes.flatMap(([x, l], i) => [150 + x * m.w, LOBES[i][1] * m.w, LOBES[i][2] * m.h * l]));
        const c = Math.cos(m.hue * Math.PI / 180);
        const s = Math.sin(m.hue * Math.PI / 180);
        gl.uniformMatrix3fv(places.hue, false, [      // CSS's hue-rotate(), column by column
            0.213 + c * 0.787 - s * 0.213, 0.213 - c * 0.213 + s * 0.143, 0.213 - c * 0.213 - s * 0.787,
            0.715 - c * 0.715 - s * 0.715, 0.715 + c * 0.285 + s * 0.14, 0.715 - c * 0.715 + s * 0.715,
            0.072 - c * 0.072 + s * 0.928, 0.072 - c * 0.072 - s * 0.283, 0.072 + c * 0.928 + s * 0.072,
        ]);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
    };
}

// Runs it on a canvas till the function it gives back is called. `voice` says
// how loud the voice is right now, 0 to 1.
export function startGlow(canvas: HTMLCanvasElement, voice: () => number): () => void {
    const paint = painter(canvas);
    if (!paint) return () => {};
    const still = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    let [level, time, last, travel, frame] = [0, 0, 0, 0, 0];
    let parts = [0, 0, 0];
    const step = (now: number) => {
        frame = requestAnimationFrame(step);
        if (last && now - last < 14) return;          // 60 pictures a second at most
        const dt = last ? Math.min(0.05, (now - last) / 1000) : 1 / 60;
        last = now;
        time += dt;
        // It rises quickly with the voice and settles slowly after it.
        const heard = (v: number, gate: number) => (v <= gate ? 0 : (1 - Math.exp(-3 * (v - gate) / (1 - gate))) / (1 - Math.exp(-3)));
        const follow = (from: number, to: number, fall: number) => from + (to - from) * (1 - Math.exp(-dt / (to > from ? 0.325 : fall)));
        const v = Math.max(0, Math.min(1, voice()));
        level = follow(level, heard(v, 0.015), 0.86);
        parts = [v, v * (0.72 + 0.28 * Math.sin(time * 9.1)), v * (0.6 + 0.4 * Math.sin(time * 13.7 + 2))]
            .map((to, i) => follow(parts[i], heard(to, 0.009), 0.989));
        const breath = still ? 0.5 : 0.5 + 0.5 * Math.sin(2 * Math.PI * time / 5.2);
        const up = level + (1 - level) * 0.18 * breath;
        if (!still) travel = (travel + 75 * up * dt) % RING;
        paint({
            w: 0.85 + 0.45 * up, h: 0.5 + 3 * up, lift: 87.5 * up, glow: 0.15 + 0.85 * up, level, time,
            hue: still ? 0 : -24 * Math.cos(2 * Math.PI * time / 12),
            lobes: LOBES.map(([x, , , part]) => {
                const to = (x * GAP + travel + RING * 1.5) % RING - RING / 2;
                return [to, (0.6 + 0.7 * parts[part]) * Math.max(0, 1 - (to / (RING / 2 + 4)) ** 2)];
            }),
        });
    };
    frame = requestAnimationFrame(step);
    return () => {
        cancelAnimationFrame(frame);
        canvas.getContext('webgl')?.getExtension('WEBGL_lose_context')?.loseContext();
    };
}
