// The distortion-waves library (0.1.0, the app's: ui/node_modules/distortion-waves), its
// WaveController alone, as the global AutoCuaWave, for tab_wave.js. Built from its
// dist/index.es.js with the app's rolldown (ui/node_modules/.bin/rolldown), as an iife,
// minified, with react and react/jsx-runtime aliased to an empty stand-in module, since
// WaveController uses no React. Its licence:
//
// MIT License
//
// Copyright (c) 2026 Jakub Antalik
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in all
// copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
// SOFTWARE.
var AutoCuaWave=(function(e){Object.defineProperty(e,Symbol.toStringTag,{value:`Module`});let t={colorful:{colors:[[255,201,21],[126,196,255],[180,40,230],[235,100,160],[255,176,122],[154,160,255],[127,217,238]],ahead:[255,122,182],behind:[90,190,255]},green:{colors:[[53,186,0],[140,235,90],[0,196,110],[190,250,130],[40,160,60],[110,225,160],[90,210,40]],ahead:[196,255,120],behind:[0,150,70]},ocean:{colors:[[40,120,255],[90,200,255],[20,80,200],[120,230,240],[60,150,255],[150,180,255],[0,180,220]],ahead:[150,230,255],behind:[30,70,220]},sunset:{colors:[[255,140,60],[255,90,120],[255,200,80],[240,70,90],[255,170,120],[220,90,200],[255,120,80]],ahead:[255,220,120],behind:[200,60,160]},mono:{colors:[[240,240,245],[200,205,215],[255,255,255],[170,175,190],[225,228,235],[190,195,205],[245,245,250]],ahead:[255,255,255],behind:[160,165,180]}},n=(e,t,n)=>[e[0]+(t[0]-e[0])*n,e[1]+(t[1]-e[1])*n,e[2]+(t[2]-e[2])*n];function r(e){return{colors:[e,n(e,[255,255,255],.25),e,n(e,[0,0,0],.15)],ahead:n(e,[255,255,255],.45),behind:n(e,[0,0,0],.3)}}function i(e){let t=parseInt(e.replace(`#`,``),16);return[t>>16&255,t>>8&255,t&255]}function a(e){let n={type:e,anticipation:.5,travel:2.28,launchGap:0,linger:-.35,rimFade:3.03,returnSpeed:1.45,pull:24,inhale:56,gatherGlow:.33,gatherDots:1,amplitude:34,lensWidth:150,aberration:.78,swell:22,blur:18,blurAhead:90,blurBehind:240,lead:130,tail:300,strength:.92,rimWidth:14,rimUnevenness:1,rimStrength:.82,rimSoftness:343,cornerRadius:62,rimPulse:.6,hairlineWidth:1.5,hairlineOpacity:.9,hairlineWhite:.95,hairlineLinger:.47,hairlineFade:3,orientation:.5,particleCount:64,particleSize:1.8,particleReach:150,particleFlight:30,particleGap:24,particleLife:2.19,particleSpread:1,palette:t.colorful};return e===`center`?{...n,anticipation:.25,travel:3.43,rimFade:2.51,hairlineLinger:.96,strength:.6,rimStrength:.6,aberration:0,gatherGlow:0,gatherDots:0,particleCount:89,particleLife:3.93,particleSpread:.64,palette:t.green,cornerRadius:48,pull:14.4,inhale:33.6,amplitude:20.4,lensWidth:90,swell:13.2,blur:10.8,blurAhead:54,blurBehind:144,lead:78,tail:180,rimSoftness:205.8,particleReach:90,particleFlight:18,particleGap:11}:n}function o(e){return e.anticipation+Math.max(e.travel*.6,e.linger+e.rimFade,e.linger+e.hairlineLinger+e.hairlineFade,e.particleLife)}function s(e,t,n,r){let i=(e,t,n)=>{let r=1-e;return 3*r*r*e*t+3*r*e*e*n+e*e*e};return a=>{if(a<=0)return 0;if(a>=1)return 1;let o=0,s=1;for(let t=0;t<24;t++){let t=(o+s)/2;i(t,e,n)<a?o=t:s=t}return i((o+s)/2,t,r)}}let c=s(.22,1,.36,1),l=[.22,1,.36,1],u=c;function d(e){let t=e.easeX1??.22,n=e.easeY1??1,r=e.easeX2??.36,i=e.easeY2??1;return t===.22&&n===1&&r===.36&&i===1?c:((t!==l[0]||n!==l[1]||r!==l[2]||i!==l[3])&&(l=[t,n,r,i],u=s(Math.min(Math.max(t,0),1),n,Math.min(Math.max(r,0),1),i)),u)}let f=s(.42,0,.58,1),p=(e,t,n)=>{let r=Math.min(Math.max((n-e)/(t-e),0),1);return r*r*(3-2*r)};function m(){return{ox:0,oy:0,tilt:0,spine:0,radius:0,moved:0,squash:1,time:0,energy:0,swell:0,width:0,height:0,gravity:0,glow:0,clearRadius:0,hairClearRadius:0,rim:0,sparkle:0,flying:0,launched:!1,hasCleared:!1,ring:!1,sideways:!1,hold:0}}function h(e,t,n,r,i,a,s){let c=o(i),l=Math.min(Math.max(e,0),1)*c,u=l-i.anticipation,h=p(0,Math.max(i.anticipation,.001),l),g=Math.min(Math.max(u/i.travel,0),1),_=d(i)(g),v=i.type===`center`,y=i.type===`horizontal`,b=v?1:1.4,x=t.x+t.w/2,S=t.y+t.h/2,C=Math.min(t.w,t.h)/2,w=y?t.h:t.w,T=v?0:Math.max(0,w/2-C),E=y?Math.PI/2:0,D=Math.cos(E),O=Math.sin(E),k=0;if(!v&&a){let e=y?a.y-S:a.x-x;k=Math.min(Math.max(e/Math.max(w/2,1),-1),1)}let A=k*w/2*i.orientation,j=k*i.orientation*.45,M=E+j,N=p(0,.45,_),ee=Math.cos(M),P=Math.sin(M),F=0;for(let e=0;e<4;e++){let t=(e&1?n:0)-x-A*D,i=(e&2?r:0)-S-A*O;F=Math.max(F,Math.hypot((ee*t+P*i)*b,-P*t+ee*i))}let te=F+(i.swell+60)*b,ne=1-p(.2,.55,g),I=C+Math.max(i.launchGap,0),L=u<0?I+i.inhale*(1-h):I+(te+100-I)*_,R=Math.min(.5*Math.max(i.gatherGlow,0),1),z=C-i.rimSoftness,B=F+(i.rimSoftness+i.swell)*b,V=s??m(),H=p(0,.1,_);return V.ox=x+A*H*D,V.oy=S+A*H*O,V.tilt=E+j*H,V.spine=T*(1-N),V.radius=L,V.moved=_,V.squash=1+(b-1)*p(0,.5,_),V.time=l,V.energy=p(0,.05,g)*ne,V.swell=i.swell*p(0,.3,_),V.width=n,V.height=r,V.gravity=i.pull*h*(1-p(0,.22,u)),V.glow=u<0?R*h:(R+(1-R)*p(0,.07,g))*ne,V.clearRadius=z+(B-z)*f((u-i.linger)/Math.max(i.rimFade,.01)),V.hairClearRadius=z+(B-z)*f((u-i.linger-i.hairlineLinger)/Math.max(i.hairlineFade,.01)),V.rim=i.rimStrength*p(0,.1,g)*(1-p(.9,1,l/c)),V.sparkle=p(0,Math.max(i.anticipation,.001)*.35,l),V.flying=Math.max(u,0),V.launched=u>0,V.hasCleared=L>te,V.ring=v,V.sideways=y,V.hold=v?C:0,V}let g=/* @__PURE__ */ new Float32Array(21),_=(e,t,n)=>{let r=Math.sin(e*t+n)*43758.5453;return r-Math.floor(r)};function v(e,t,n,r,i){let a=4*(Math.max(t/2-r,0)+Math.max(n/2-r,0)+.5*Math.PI*r),o=g;for(let t=0;t<7;t++){let n=_(t,12.9898,1.3),r=_(t,78.233,4.1),s=_(t,39.425,2.7),c=a*(t+.35*n)/7+e*(-22+44*r)*(1+2*i),l=a/7*(.2+.25*s),u=(.25+.3*i)*Math.sin(e*(1.1+1.2*n)*(1+i)+t*2.4);o[t*3]=c,o[t*3+1]=l,o[t*3+2]=(.2+2.6*r)*(1+u)}return o}let y=(e,t,n)=>{let r=Math.sin(e*12.9898+t*78.233+n*37.719)*43758.5453;return r-Math.floor(r)};function b(e){let t=[];for(let n=0;n<Math.round(e.particleCount);n++){let r=n+1,i=e=>r*e%1,a=i(.5497004779);t.push({index:r,column:(i(.7548776662)*2-1)*.92,heading:i(.7548776662)*2*Math.PI,pace:.35+.72*Math.sqrt(i(.8191725134)),drift:15+50*i(.6710436067),sway:3+11*i(.4142135624),swayRate:2.5+3.5*i(.7320508076),twinkleRate:8+12*i(.2360679775),phase:i(.6180339887)*2*Math.PI,life:e.particleLife*(.4+.6*i(.6457513111)),size:e.particleSize*(.55+.45*a*a),brightness:.3+.7*i(.6055512755),hop:.16+.14*i(.1231056256),hopOffset:i(.472135955)})}return t}function x(e,t,n,r,i={x:0,y:0,a:0}){let a=.5+.5*Math.sin(t.time*e.twinkleRate+e.phase),o=e.brightness*(.7+.3*a),s=Math.min(Math.max(r.particleSpread,0),1),c=n.x+n.w/2,l=n.y+n.h/2;if(!t.launched){let a=t.time/e.hop+e.hopOffset,s=Math.floor(a),u=a-s,d=p(0,.25,u)*(1-p(.55,1,u)),f=1-p(r.anticipation*.75,r.anticipation,t.time),m=t.sparkle*d*f*o*r.gatherDots;if(t.ring){let t=y(e.index,s,1)*2*Math.PI,a=Math.min(n.w,n.h)/2+r.particleGap+r.particleFlight,o=a+Math.max(r.particleReach-a,0)*y(e.index,s,2)-r.particleFlight*u*u;return i.x=c+Math.cos(t)*o,i.y=l+Math.sin(t)*o,i.a=m,i}let h=(t.sideways?n.h:n.w)/2,g=(t.sideways?n.w:n.h)/2,_=(y(e.index,s,1)*2-1)*(h+24),v=r.particleGap+r.particleFlight,b=v+Math.max(r.particleReach-v,0)*y(e.index,s,2),x=Math.min(n.w,n.h)/2,S=g+b,C=Math.min(Math.max(_,-h+x),h-x),w=t.sideways?c+S:c+_,T=t.sideways?l+_:l-S,E=(t.sideways?c+g:c+C)-w,D=(t.sideways?l+C:l-g)-T,O=Math.max(Math.hypot(E,D),1),k=r.particleFlight*u*u;return i.x=w+E/O*k,i.y=T+D/O*k,i.a=m,i}let u=(1-p(e.life*.55,e.life,t.flying))*o,d=e.sway*Math.sin(e.swayRate*t.flying+e.phase)*Math.min(t.flying/.25,1);if(t.ring){let r=Math.min(n.w,n.h)/2,a=r+((t.radius-r)*e.pace+e.drift*t.flying)*s,o=Math.cos(e.heading),c=Math.sin(e.heading);return i.x=t.ox+o*a-c*d,i.y=t.oy+c*a+o*d,i.a=u,i}let f=Math.min(n.w,n.h)/2,m=1+.22*t.moved*e.pace*s,h=e.column*(t.sideways?n.h:n.w)/2*m+d,g=(f+(t.radius-f)*e.pace*s)*(1-.3*e.column*e.column)+e.drift*t.flying*s,_=Math.cos(t.tilt),v=Math.sin(t.tilt);return i.x=t.ox+_*h+v*g,i.y=t.oy+v*h-_*g,i.a=u,i}function S(e){let t=e=>{let t=e/255;return t<=.04045?t/12.92:((t+.055)/1.055)**2.4},[n,r,i]=[t(e[0]),t(e[1]),t(e[2])],a=Math.cbrt(.4122214708*n+.5363325363*r+.0514459929*i),o=Math.cbrt(.2119034982*n+.6806995451*r+.1073969566*i),s=Math.cbrt(.0883024619*n+.2817188376*r+.6299787005*i);return[.2104542553*a+.793617785*o-.0040720468*s,1.9779984951*a-2.428592205*o+.4505937099*s,.0259040371*a+.7827717662*o-.808675766*s]}let C=`#version 300 es
in vec2 aPos;
out vec2 vUv;
void main() {
  vUv = aPos * 0.5 + 0.5;
  gl_Position = vec4(aPos, 0.0, 1.0);
}`,w=`#version 300 es
precision highp float;
uniform vec2 uSize;
uniform vec2 uPx;
uniform float uF[19];
uniform sampler2D uC0;
uniform sampler2D uC1;
uniform sampler2D uC2;
uniform sampler2D uR0;
uniform sampler2D uR1;
uniform sampler2D uR2;
uniform int uContent;
uniform int uRevealed;
uniform int uLens;
uniform int uLive;
uniform int uSame;
uniform int uRound;
uniform float uFloor;
uniform float uAmplitude;
uniform float uLensWidth;
uniform float uAberration;
uniform float uBlur;
uniform float uBlurAhead;
uniform float uBlurBehind;
uniform float uNear;
uniform vec3 uPal[9];
uniform int uPalCount;
uniform vec3 uAhead;
uniform vec3 uBehind;
uniform float uLead;
uniform float uTail;
uniform float uStrength;
uniform float uRimWidth;
uniform float uRimSoftness;
uniform float uCorner;
uniform float uUneven;
uniform float uPulse;
uniform float uHairW;
uniform float uHairO;
uniform float uHairWhite;
uniform vec3 uLumps[7];
out vec4 outColor;

const float coverZone = ${60 .toFixed(1)};
const float PI = 3.14159265;

struct Field { float d; vec2 n; vec2 q; vec2 raw; float g; };

float heldAt(vec2 p) {
  if (uF[16] <= 0.0) return 1.0;
  return smoothstep(uF[16] * 0.9, uF[16] * 1.8, length(p - vec2(uF[0], uF[1])));
}

Field fieldAt(vec2 p) {
  vec2 raw = p - vec2(uF[0], uF[1]);
  float cs = cos(uF[14]), sn = sin(uF[14]);
  vec2 q = vec2(cs * raw.x + sn * raw.y, -sn * raw.x + cs * raw.y);
  float spine = uF[2], radius = uF[3], squash = uF[4], time = uF[5], swell = uF[7];
  float mx = q.x * squash;
  vec2 v = vec2(max(abs(mx) - spine, 0.0), q.y);
  float l = max(length(v), 1e-3);
  vec2 grad = vec2(v.x * sign(q.x) * squash, v.y) / l;
  float g = max(length(grad), 1e-3);
  float bend;
  if (uF[15] > 0.5) {
    float a = atan(q.y, q.x);
    bend = 0.62 * sin(2.0 * a + time * 1.1) + 0.38 * sin(3.0 * a - time * 1.5 + 1.7);
  } else {
    float s = mx * 0.0058;
    bend = 0.62 * sin(s + time * 1.1) + 0.38 * sin(s * 2.1 - time * 1.5 + 1.7);
  }
  vec2 n = grad / g;
  Field o;
  o.d = (l - radius) / g + swell * bend;
  o.n = vec2(cs * n.x - sn * n.y, sn * n.x + cs * n.y);
  o.q = q;
  o.raw = raw;
  o.g = g;
  return o;
}

/* The progressive blur, as the stacked blurred copies: near over sharp, far
   over that, each taking over where the last ends.

   Every read names its level. These calls sit inside branches that differ
   from one pixel to the next, where the derivatives a plain texture() picks
   its mip level from are undefined: along each branch's boundary it would
   read a far smaller level, and draw the boundary as a thin dotted line. */
vec3 side(sampler2D a, sampler2D b, sampler2D c, vec2 s, float tn, float tf) {
  vec2 uv = clamp(s, vec2(0.5), uSize - 0.5) / uSize;
  vec3 col = textureLod(a, uv, 0.0).rgb;
  if (tn > 0.0) col = mix(col, textureLod(b, uv, 0.0).rgb, tn);
  if (tf > 0.0) col = mix(col, textureLod(c, uv, 0.0).rgb, tf);
  return col;
}

const vec3 spectrum[5] = vec3[5](
  vec3(0.571, 0.0, 0.0), vec3(0.343, 0.206, 0.0), vec3(0.086, 0.588, 0.086), vec3(0.0, 0.206, 0.343), vec3(0.0, 0.0, 0.571)
);

vec3 lensed(int which, vec2 s, vec2 split, float tn, float tf) {
  if (dot(split, split) < 0.0625) {
    return which == 0 ? side(uC0, uC1, uC2, s, tn, tf) : side(uR0, uR1, uR2, s, tn, tf);
  }
  vec3 o = vec3(0.0);
  for (int i = 0; i < 5; i++) {
    float along = float(i) / 4.0 * 2.0 - 1.0;
    vec3 c = which == 0 ? side(uC0, uC1, uC2, s + split * along, tn, tf) : side(uR0, uR1, uR2, s + split * along, tn, tf);
    o += c * spectrum[i];
  }
  return o;
}

float continuousRectSDF(vec2 p, vec2 halfSize, float radius) {
  float a = min(radius * 1.528665, min(halfSize.x, halfSize.y));
  vec2 q = abs(p) - (halfSize - a);
  if (q.x <= 0.0 || q.y <= 0.0) return max(abs(p.x) - halfSize.x, abs(p.y) - halfSize.y);
  const float n = 3.26;
  vec2 u = q / a;
  float norm = pow(pow(u.x, n) + pow(u.y, n), 1.0 / n);
  vec2 gg = pow(u / max(norm, 1e-4), vec2(n - 1.0));
  return (norm - 1.0) * a / max(length(gg), 1e-3);
}

/* The area's edge: the continuous corners of an iOS screen, or the circular
   ones CSS draws. */
float edgeSDF(vec2 p, vec2 halfSize, float radius) {
  if (uRound == 0) return continuousRectSDF(p, halfSize, radius);
  float r = min(radius, min(halfSize.x, halfSize.y));
  vec2 q = abs(p) - (halfSize - r);
  return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

vec2 perimeterAt(vec2 p, vec2 halfSize, float r) {
  float ex = max(halfSize.x - r, 0.0);
  float ey = max(halfSize.y - r, 0.0);
  float arc = 0.5 * PI * r;
  float P = 4.0 * (ex + ey + arc);
  float ax = abs(p.x), ay = abs(p.y);
  if (ax > ex && ay > ey) {
    vec2 v = p - vec2(sign(p.x) * ex, sign(p.y) * ey);
    float a, base;
    if (p.x >= 0.0 && p.y < 0.0) { a = atan(v.x, -v.y); base = ex; }
    else if (p.x >= 0.0) { a = atan(v.y, v.x); base = ex + arc + 2.0 * ey; }
    else if (p.y >= 0.0) { a = atan(-v.x, v.y); base = 3.0 * ex + 2.0 * arc + 2.0 * ey; }
    else { a = atan(-v.y, -v.x); base = 3.0 * ex + 3.0 * arc + 4.0 * ey; }
    return vec2(base + r * clamp(a, 0.0, 0.5 * PI), P);
  }
  bool sideHit = ax > ex ? true : (ay > ey ? false : (halfSize.x - ax) < (halfSize.y - ay));
  if (sideHit) return vec2(p.x >= 0.0 ? ex + arc + (p.y + ey) : 3.0 * ex + 3.0 * arc + 2.0 * ey + (ey - p.y), P);
  return vec2(p.y < 0.0 ? (p.x >= 0.0 ? p.x : P + p.x) : ex + 2.0 * arc + 2.0 * ey + (ex - p.x), P);
}

float rimThickness(float s, float P) {
  float t = 0.08;
  for (int i = 0; i < 7; i++) {
    float ds = s - uLumps[i].x;
    ds -= P * floor(ds / P + 0.5);
    float k = ds / uLumps[i].y;
    t += uLumps[i].z * exp(-k * k);
  }
  return t / 1.0498;
}

float dither(vec2 p) { return fract(52.9829189 * fract(dot(p, vec2(0.06711056, 0.00583715)))) - 0.5; }

vec3 paletteAt(float u) {
  float x = fract(u) * float(uPalCount);
  int i = min(int(x), uPalCount - 1);
  int j = i + 1 == uPalCount ? 0 : i + 1;
  float m = fract(x);
  m = m * m * (3.0 - 2.0 * m);
  return mix(uPal[i], uPal[j], m);
}

vec3 oklabToSRGB(vec3 c) {
  float l = c.x + 0.3963377774 * c.y + 0.2158037573 * c.z;
  float m = c.x - 0.1055613458 * c.y - 0.0638541728 * c.z;
  float s = c.x - 0.0894841775 * c.y - 1.2914855480 * c.z;
  l = l * l * l; m = m * m * m; s = s * s * s;
  vec3 lin = clamp(vec3(
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s
  ), 0.0, 1.0);
  return mix(12.92 * lin, 1.055 * pow(lin, vec3(1.0 / 2.4)) - 0.055, step(vec3(0.0031308), lin));
}

void main() {
  vec2 p = vec2(gl_FragCoord.x, uPx.y - gl_FragCoord.y) * (uSize.x / uPx.x);

  if (uLive == 0) {
    outColor = vec4(uRevealed == 1 ? textureLod(uR0, p / uSize, 0.0).rgb : textureLod(uC0, p / uSize, 0.0).rgb, 1.0);
    return;
  }

  Field w = fieldAt(p);
  float energy = uF[6], gravity = uF[10];
  float held = heldAt(p);

  // ─── The two screens, through the swell (waveLens) ───
  vec2 s = p;
  vec2 split = vec2(0.0);
  if (uLens == 1) {
    float u = w.d / (uLensWidth * (w.d > 0.0 ? 0.85 : 1.5));
    float lift = exp(-u * u);
    float r = max(length(w.raw), 1.0);
    vec2 swollen = w.n * energy * uAmplitude * lift * held;
    vec2 inward = w.raw / r;
    s = p - swollen + inward * gravity * exp(-r / 900.0) * held;
    split = (swollen - inward * gravity * exp(-r / 240.0) * held) * uAberration;
  }
  // The progressive blur, read where the pixel is (waveBlurMask).
  float bu = w.d / (w.d > 0.0 ? uBlurAhead : uBlurBehind);
  float radius = energy * uBlur * exp(-bu * bu) * held;
  float tn = clamp(radius / max(uNear, 1e-3), 0.0, 1.0);
  tn = tn * tn * (3.0 - 2.0 * tn);
  float tf = clamp((radius - uNear) / max(uBlur - uNear, 1e-3), 0.0, 1.0);
  tf = tf * tf * (3.0 - 2.0 * tf);

  float cover = 1.0;
  if (uContent == 1 && uF[17] > 0.5) cover = smoothstep(-coverZone, coverZone, w.d);
  if (uContent == 0) cover = 0.0;

  // How much of this pixel the canvas owns. All of it when opaque; over a
  // page, only what the wave changes: where the lens moves, splits or blurs
  // the screen, and where the revealed screen has taken over from the
  // content the page is still showing. Each reaches 1 well before its
  // effect can be seen, so the hand-over to the page has no seam.
  float own = uFloor;
  if (own < 1.0) {
    float moved = max(smoothstep(0.03, 0.4, length(s - p)), smoothstep(0.03, 0.4, length(split)));
    own = max(own, max(moved, smoothstep(0.0, 0.6, radius)));
    if (uSame == 0 && uContent == 1) own = max(own, 1.0 - smoothstep(0.9, 1.0, cover));
  }

  vec3 col = vec3(0.0);
  if (own > 0.0) {
    if (uSame == 1) {
      col = lensed(0, s, split, tn, tf);
    } else {
      bool showRevealed = uRevealed == 1 && w.d <= coverZone + 6.0 && cover < 1.0;
      if (showRevealed) col = lensed(1, s, split, tn, tf);
      if (cover > 0.0) col = mix(col, lensed(0, s, split, tn, tf), cover);
    }
  }

  // ─── The colour (waveBand) ───
  float d = w.d, time = uF[5], glow = uF[11], rim = uF[13];
  vec2 c = p - uSize * 0.5;
  float inset = max(-edgeSDF(c, uSize * 0.5, uCorner), 0.0);
  bool nearEdge = rim > 0.0 && inset < max(uRimWidth * 2.2 * (1.0 + 1.9 * uUneven), uHairW * 0.5 + 0.75);
  if (glow <= 0.0 && !nearEdge) {
    outColor = vec4((col + dither(gl_FragCoord.xy) / 255.0) * own, own);
    return;
  }
  bool ring = uF[15] > 0.5;
  float turn = atan(w.q.y, w.q.x);
  float along = w.q.x * 0.0068;
  float lobes = ring
    ? 0.5 + 0.5 * sin(2.0 * turn + time * 1.4) * cos(turn - time * 0.7 + 1.2)
    : 0.5 + 0.5 * sin(along * 1.3 + time * 1.4) * cos(along * 0.6 - time * 0.7 + 1.2);
  float bandA = 0.0;
  if (glow > 0.0 && d < uLead) {
    if (d >= 0.0) {
      float k = 1.0 - d / uLead;
      bandA = k * k * k * (k * (k * 6.0 - 15.0) + 10.0);
    } else {
      bandA = pow(1.0 - clamp(-d / (uTail * mix(0.6, 1.3, lobes)), 0.0, 1.0), 2.3);
    }
    bandA *= glow * uStrength * mix(0.6, 1.0, exp(-inset / 140.0)) * held;
  }
  float aroundA = atan(c.y / uSize.y, c.x / uSize.x);
  float rimA = 0.0;
  float hairA = 0.0;
  float shimmer = 0.5;
  if (nearEdge) {
    vec2 edge = perimeterAt(c, uSize * 0.5, uCorner);
    float thickness = 1.0;
    if (uUneven > 0.0) thickness = max(1.0 + (rimThickness(edge.x, edge.y) - 1.0) * uUneven, 0.04);
    float hk = inset / (uRimWidth * thickness);
    float hug = exp(-hk * hk);
    float reached = 1.0 - smoothstep(-uLead * 0.7, uLead * 0.5, d);
    float kept = smoothstep(-uRimSoftness, uRimSoftness, d + (uF[3] - uF[12]) / w.g);
    shimmer = 0.5 + 0.5 * sin(time * 3.4 - edge.x / edge.y * 4.0 * PI);
    rimA = hug * reached * kept * rim * mix(1.0, 0.7 + 0.3 * shimmer, uPulse);
    if (uHairW > 0.0) {
      float line = 1.0 - smoothstep(uHairW * 0.5, uHairW * 0.5 + 0.75, inset);
      float hairKept = smoothstep(-uRimSoftness, uRimSoftness, d + (uF[3] - uF[18]) / w.g);
      hairA = line * reached * hairKept * rim * uHairO
        * mix(0.5, 1.0, smoothstep(0.1, 1.5, thickness))
        * mix(1.0, 0.55 + 0.45 * shimmer, uPulse);
    }
  }
  float a = 1.0 - (1.0 - bandA) * (1.0 - rimA);
  float total = 1.0 - (1.0 - a) * (1.0 - hairA);
  if (total <= 0.0005) {
    outColor = vec4((col + dither(gl_FragCoord.xy) / 255.0) * own, own);
    return;
  }
  float flow = 0.62 + (ring ? turn / (2.0 * PI) : along * 0.2) + time * 0.13 + d * 0.0015 + (ring ? 0.0 : 0.05 * sin(w.q.y * 0.009 + time));
  vec3 lab = paletteAt(flow);
  lab = mix(lab, uAhead, 0.5 * exp(-pow((d - 30.0) / 50.0, 2.0)));
  lab = mix(lab, uBehind, 0.5 * exp(-pow((d + 84.0) / 72.0, 2.0)));
  lab.yz *= 1.22;
  lab = mix(lab, vec3(0.99, 0.0, 0.0), 0.7 * exp(-pow((d + 8.0) / 26.0, 2.0)));
  vec3 rimLab = paletteAt(aroundA / (2.0 * PI) + time * (0.12 + 0.25 * uPulse) + inset * 0.0012);
  rimLab.yz *= 1.1;
  lab = mix(lab, rimLab, rimA / (rimA + bandA + 1e-4));
  vec3 rgb = oklabToSRGB(lab);
  if (hairA > 0.0) {
    vec3 hair = mix(oklabToSRGB(rimLab), vec3(1.0), uHairWhite * (0.5 + 0.5 * shimmer));
    rgb = (rgb * a * (1.0 - hairA) + hair * hairA) / total;
  }
  float noise = dither(gl_FragCoord.xy) * 2.0 / 255.0;
  // The colour over the screens, as the band view over the transition —
  // premultiplied, so it lies as well over the page where the canvas is clear.
  float over = clamp(total + noise, 0.0, 1.0);
  outColor = vec4(col * own * (1.0 - over) + clamp(rgb + noise, 0.0, 1.0) * over, 1.0 - (1.0 - own) * (1.0 - over));
}`;function T(e,t,n){let r=e.createShader(t);if(e.shaderSource(r,n),e.compileShader(r),!e.getShaderParameter(r,e.COMPILE_STATUS))throw Error(`${t===e.VERTEX_SHADER?`vertex`:`fragment`} shader: ${e.isContextLost()?`context lost`:e.getShaderInfoLog(r)}`);return r}function E(e,t,n){let r=e.createProgram();if(e.attachShader(r,T(e,e.VERTEX_SHADER,t)),e.attachShader(r,T(e,e.FRAGMENT_SHADER,n)),e.bindAttribLocation(r,0,`aPos`),e.bindAttribLocation(r,0,`aDot`),e.linkProgram(r),!e.getProgramParameter(r,e.LINK_STATUS))throw Error(e.getProgramInfoLog(r)||`link`);let i=/* @__PURE__ */ new Map;return{p:r,loc:t=>(i.has(t)||i.set(t,e.getUniformLocation(r,t)),i.get(t))}}let D=[`uC0`,`uC1`,`uC2`,`uR0`,`uR1`,`uR2`];function O(e){let t=e;return{w:t.naturalWidth||t.videoWidth||t.displayWidth||t.width||1,h:t.naturalHeight||t.videoHeight||t.displayHeight||t.height||1}}var k=class{constructor(e,t={}){this.canvas=e,this.screens={content:null,revealed:null},this.blank=null,this.sizePt={w:1,h:1},this.farBlur=-1,this.field=/* @__PURE__ */ new Float32Array(19),this.dotsSize=0,this.pal=/* @__PURE__ */ new Float32Array(27),this.palKey=null,this.ahead=/* @__PURE__ */ new Float32Array(3),this.behind=/* @__PURE__ */ new Float32Array(3),this.scratches=/* @__PURE__ */ new Map,this.alpha=!!t.alpha;let n=e.getContext(`webgl2`,{antialias:!1,premultipliedAlpha:!0,alpha:this.alpha,depth:!1,stencil:!1,preserveDrawingBuffer:!1});this.ok=!!n,this.gl=n,n?(this.main=E(n,C,w),this.blur=E(n,C,`#version 300 es
precision highp float;
in vec2 vUv;
uniform sampler2D uTex;
uniform vec2 uStep;
uniform float uSigma;
out vec4 outColor;
void main() {
  float r = ceil(uSigma * 3.0);
  vec4 acc = vec4(0.0);
  float wsum = 0.0;
  for (float i = -48.0; i <= 48.0; i += 1.0) {
    if (abs(i) > r) continue;
    float w = exp(-0.5 * i * i / (uSigma * uSigma));
    acc += texture(uTex, vUv + uStep * i) * w;
    wsum += w;
  }
  outColor = acc / wsum;
}`),this.copy=E(n,C,`#version 300 es
precision highp float;
in vec2 vUv;
uniform sampler2D uTex;
uniform float uLod;
out vec4 outColor;
void main() { outColor = textureLod(uTex, vUv, uLod); }`),this.dot=E(n,`#version 300 es
in vec3 aDot;
uniform vec2 uSize;
uniform float uPoint;
out float vA;
void main() {
  vec2 clip = vec2(aDot.x / uSize.x * 2.0 - 1.0, 1.0 - aDot.y / uSize.y * 2.0);
  gl_Position = vec4(clip, 0.0, 1.0);
  gl_PointSize = uPoint;
  vA = aDot.z;
}`,`#version 300 es
precision highp float;
in float vA;
uniform float uScale;
uniform float uPoint;
out vec4 outColor;
void main() {
  float a = fract(vA);
  float size = floor(vA) / 10.0;
  float r = length(gl_PointCoord - 0.5) * uPoint;
  float edge = size * uScale * 0.5;
  float cov = clamp(edge - r + 0.5, 0.0, 1.0);
  outColor = vec4(vec3(1.0) * a * cov, a * cov);
}`),this.quad=n.createBuffer(),n.bindBuffer(n.ARRAY_BUFFER,this.quad),n.bufferData(n.ARRAY_BUFFER,new Float32Array([-1,-1,1,-1,-1,1,1,1]),n.STATIC_DRAW),this.dots=n.createBuffer()):(this.quad=this.dots=null,this.main=this.blur=this.copy=this.dot=null)}get lost(){return!this.ok||this.gl.isContextLost()}get maxTextureSize(){return this.ok?this.gl.getParameter(this.gl.MAX_TEXTURE_SIZE):0}has(e){return!!this.screens[e]}texture(e,t,n,r=!1){let i=this.gl,a=i.createTexture();return i.bindTexture(i.TEXTURE_2D,a),i.pixelStorei(i.UNPACK_PREMULTIPLY_ALPHA_WEBGL,!1),n?i.texImage2D(i.TEXTURE_2D,0,i.RGBA,i.RGBA,i.UNSIGNED_BYTE,n):i.texImage2D(i.TEXTURE_2D,0,i.RGBA,e,t,0,i.RGBA,i.UNSIGNED_BYTE,null),i.texParameteri(i.TEXTURE_2D,i.TEXTURE_MIN_FILTER,r?i.LINEAR_MIPMAP_LINEAR:i.LINEAR),i.texParameteri(i.TEXTURE_2D,i.TEXTURE_MAG_FILTER,i.LINEAR),i.texParameteri(i.TEXTURE_2D,i.TEXTURE_WRAP_S,i.CLAMP_TO_EDGE),i.texParameteri(i.TEXTURE_2D,i.TEXTURE_WRAP_T,i.CLAMP_TO_EDGE),r&&i.generateMipmap(i.TEXTURE_2D),a}target(e,t){let n=this.gl,r=this.texture(e,t),i=n.createFramebuffer();return n.bindFramebuffer(n.FRAMEBUFFER,i),n.framebufferTexture2D(n.FRAMEBUFFER,n.COLOR_ATTACHMENT0,n.TEXTURE_2D,r,0),{tex:r,fb:i,w:e,h:t}}drop(e){e&&(this.gl.deleteTexture(e.tex),this.gl.deleteFramebuffer(e.fb))}quadDraw(e){let t=this.gl;t.useProgram(e.p),t.bindBuffer(t.ARRAY_BUFFER,this.quad),t.enableVertexAttribArray(0),t.vertexAttribPointer(0,2,t.FLOAT,!1,0,0),t.drawArrays(t.TRIANGLE_STRIP,0,4)}blurred(e,t,n,r,i){let a=this.gl,o=r*(t/this.sizePt.w),s=Math.max(1,Math.round(o/5)),c=Math.max(1,Math.round(t/s)),l=Math.max(1,Math.round(n/s)),u=i;u&&u.w===c&&u.h===l||(this.drop(u),u=this.target(c,l));let d=this.scratch(c,l);a.viewport(0,0,c,l),a.bindFramebuffer(a.FRAMEBUFFER,u.fb),a.activeTexture(a.TEXTURE0),a.bindTexture(a.TEXTURE_2D,e),a.useProgram(this.copy.p),a.uniform1i(this.copy.loc(`uTex`),0),a.uniform1f(this.copy.loc(`uLod`),Math.log2(s)),this.quadDraw(this.copy);let f=o/s;return a.useProgram(this.blur.p),a.uniform1i(this.blur.loc(`uTex`),0),a.uniform1f(this.blur.loc(`uSigma`),Math.max(f,.01)),a.bindFramebuffer(a.FRAMEBUFFER,d.fb),a.bindTexture(a.TEXTURE_2D,u.tex),a.uniform2f(this.blur.loc(`uStep`),1/c,0),this.quadDraw(this.blur),a.bindFramebuffer(a.FRAMEBUFFER,u.fb),a.bindTexture(a.TEXTURE_2D,d.tex),a.uniform2f(this.blur.loc(`uStep`),0,1/l),this.quadDraw(this.blur),a.bindFramebuffer(a.FRAMEBUFFER,null),u}scratch(e,t){let n=`${e}x${t}`,r=this.scratches.get(n);return r||(r=this.target(e,t),this.scratches.set(n,r)),r}setScreen(e,t,n,r,i=`content`){if(!this.ok)return;let a=this.gl,{w:o,h:s}=O(e);this.sizePt.w=t,this.sizePt.h=n;let c=this.screens[i];c&&(c.w!==o||c.h!==s)&&(this.dropScreen(c),c=null),c?(a.bindTexture(a.TEXTURE_2D,c.sharp),a.pixelStorei(a.UNPACK_PREMULTIPLY_ALPHA_WEBGL,!1),a.texImage2D(a.TEXTURE_2D,0,a.RGBA,a.RGBA,a.UNSIGNED_BYTE,e),a.generateMipmap(a.TEXTURE_2D)):c={sharp:this.texture(o,s,e,!0),near:null,far:null,w:o,h:s},c.near=this.blurred(c.sharp,c.w,c.h,7,c.near),c.far=this.blurred(c.sharp,c.w,c.h,Math.max(r,7),c.far),this.screens[i]=c,this.farBlur=r}setSize(e,t){this.sizePt.w=Math.max(e,1),this.sizePt.h=Math.max(t,1)}clearScreen(e){this.ok&&(this.dropScreen(this.screens[e]),this.screens[e]=null)}dropScreen(e){e&&(this.gl.deleteTexture(e.sharp),this.drop(e.near),this.drop(e.far))}patchScreen(e,t,n,r){if(!this.ok)return;let i=this.screens[e];if(!i)return;let{w:a,h:o}=O(t);if(n<0||r<0||n+a>i.w||r+o>i.h)return;let s=this.gl;s.bindTexture(s.TEXTURE_2D,i.sharp),s.pixelStorei(s.UNPACK_PREMULTIPLY_ALPHA_WEBGL,!1),s.texSubImage2D(s.TEXTURE_2D,0,n,r,s.RGBA,s.UNSIGNED_BYTE,t),s.generateMipmap(s.TEXTURE_2D)}reblur(e){if(!this.ok)return;let t=this.screens[e];t&&(t.near=this.blurred(t.sharp,t.w,t.h,7,t.near),t.far=this.blurred(t.sharp,t.w,t.h,Math.max(this.farBlur,7),t.far))}setBlur(e){if(this.ok&&e!==this.farBlur){this.farBlur=e;for(let t of[this.screens.content,this.screens.revealed])t&&(t.far=this.blurred(t.sharp,t.w,t.h,Math.max(e,7),t.far))}}clear(){if(!this.ok)return;let e=this.gl;e.bindFramebuffer(e.FRAMEBUFFER,null),e.viewport(0,0,this.canvas.width,this.canvas.height),e.clearColor(0,0,0,0),e.clear(e.COLOR_BUFFER_BIT)}blankTexture(){if(!this.blank){let e=this.gl;this.blank=e.createTexture(),e.bindTexture(e.TEXTURE_2D,this.blank),e.texImage2D(e.TEXTURE_2D,0,e.RGBA,1,1,0,e.RGBA,e.UNSIGNED_BYTE,/* @__PURE__ */ new Uint8Array(4)),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_MIN_FILTER,e.NEAREST),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_MAG_FILTER,e.NEAREST)}return this.blank}render(e,t,n,r,i={}){if(!this.ok)return;let a=this.screens.content;if(!a&&!this.alpha)return;if(!e&&this.alpha){this.clear();return}let o=i.same?a:this.screens.revealed??a,s=this.gl,c=this.canvas.width,l=this.canvas.height;s.bindFramebuffer(s.FRAMEBUFFER,null),s.viewport(0,0,c,l),s.disable(s.BLEND);let u=this.main;s.useProgram(u.p);let d=a?null:this.blankTexture();for(let e=0;e<6;e++){let t=e<3?a:o,n=t?e%3==0?t.sharp:e%3==1?t.near.tex:t.far.tex:d;s.activeTexture(s.TEXTURE0+e),s.bindTexture(s.TEXTURE_2D,n),s.uniform1i(u.loc(D[e]),e)}s.uniform2f(u.loc(`uSize`),this.sizePt.w,this.sizePt.h),s.uniform2f(u.loc(`uPx`),c,l);let f=!!e;if(s.uniform1i(u.loc(`uLive`),+!!f),!e){s.uniform1i(u.loc(`uRevealed`),0),this.quadDraw(u);return}let p=a?Math.min(Math.max(i.gain??1,0),1):0,m=e.energy*p,h=e.gravity*p,g=this.field;g[0]=e.ox,g[1]=e.oy,g[2]=e.spine,g[3]=e.radius,g[4]=e.squash,g[5]=e.time,g[6]=m,g[7]=e.swell,g[8]=e.width,g[9]=e.height,g[10]=h,g[11]=e.glow,g[12]=e.clearRadius,g[13]=e.rim,g[14]=e.tilt,g[15]=+!!e.ring,g[16]=e.hold,g[17]=+!!e.launched,g[18]=e.hairClearRadius,s.uniform1fv(u.loc(`uF`),g);let _=m>0;s.uniform1i(u.loc(`uContent`),+!e.hasCleared),s.uniform1i(u.loc(`uRevealed`),+!!e.launched),s.uniform1i(u.loc(`uLens`),_||h>0?1:0),s.uniform1i(u.loc(`uSame`),i.same||o===a?1:0),s.uniform1i(u.loc(`uRound`),+!!i.round),s.uniform1f(u.loc(`uFloor`),Math.min(Math.max(i.floor??+!this.alpha,0),1)),s.uniform1f(u.loc(`uAmplitude`),t.amplitude),s.uniform1f(u.loc(`uLensWidth`),t.lensWidth),s.uniform1f(u.loc(`uAberration`),t.aberration),s.uniform1f(u.loc(`uBlur`),_?Math.max(t.blur,7):0),s.uniform1f(u.loc(`uBlurAhead`),t.blurAhead),s.uniform1f(u.loc(`uBlurBehind`),t.blurBehind),s.uniform1f(u.loc(`uNear`),7);let v=Math.min(t.palette.colors.length,9);if(this.palKey!==t.palette){this.palKey=t.palette;for(let e=0;e<v;e++)this.pal.set(S(t.palette.colors[e]),e*3);this.ahead.set(S(t.palette.ahead)),this.behind.set(S(t.palette.behind))}if(s.uniform3fv(u.loc(`uPal`),this.pal),s.uniform1i(u.loc(`uPalCount`),Math.max(v,1)),s.uniform3fv(u.loc(`uAhead`),this.ahead),s.uniform3fv(u.loc(`uBehind`),this.behind),s.uniform1f(u.loc(`uLead`),t.lead),s.uniform1f(u.loc(`uTail`),t.tail),s.uniform1f(u.loc(`uStrength`),t.strength),s.uniform1f(u.loc(`uRimWidth`),t.rimWidth),s.uniform1f(u.loc(`uRimSoftness`),t.rimSoftness),s.uniform1f(u.loc(`uCorner`),t.cornerRadius),s.uniform1f(u.loc(`uUneven`),t.rimUnevenness),s.uniform1f(u.loc(`uPulse`),t.rimPulse),s.uniform1f(u.loc(`uHairW`),t.hairlineWidth),s.uniform1f(u.loc(`uHairO`),t.hairlineOpacity),s.uniform1f(u.loc(`uHairWhite`),t.hairlineWhite),s.uniform3fv(u.loc(`uLumps`),n),this.quadDraw(u),r&&r.count>0){let e=this.dot;s.enable(s.BLEND),s.blendFunc(s.ONE,s.ONE_MINUS_SRC_ALPHA),s.useProgram(e.p),s.uniform2f(e.loc(`uSize`),this.sizePt.w,this.sizePt.h);let n=c/this.sizePt.w;s.uniform1f(e.loc(`uScale`),n),s.uniform1f(e.loc(`uPoint`),Math.ceil((t.particleSize+1)*n)+2),s.bindBuffer(s.ARRAY_BUFFER,this.dots),this.dotsSize<r.data.length&&(s.bufferData(s.ARRAY_BUFFER,r.data.byteLength,s.DYNAMIC_DRAW),this.dotsSize=r.data.length),s.bufferSubData(s.ARRAY_BUFFER,0,r.data,0,r.count*3),s.enableVertexAttribArray(0),s.vertexAttribPointer(0,3,s.FLOAT,!1,0,0),s.drawArrays(s.POINTS,0,r.count),s.disable(s.BLEND)}}prime(e,t,n,r,i={}){if(!this.ok)return;let a=this.gl;a.enable(a.SCISSOR_TEST),a.scissor(0,0,1,1),this.render(e,t,n,r,i),a.disable(a.SCISSOR_TEST),this.clear()}dispose(){if(!this.ok)return;let e=this.gl;this.dropScreen(this.screens.content),this.dropScreen(this.screens.revealed),this.screens={content:null,revealed:null},this.blank&&e.deleteTexture(this.blank),this.blank=null;for(let e of this.scratches.values())this.drop(e);this.scratches.clear();for(let t of[this.main,this.blur,this.copy,this.dot])e.deleteProgram(t.p);e.deleteBuffer(this.quad),e.deleteBuffer(this.dots)}};let A=`http://www.w3.org/1999/xhtml`,j=`http://www.w3.org/2000/svg`,M=RegExp(`^(?:`+(/* @__PURE__ */ `animation.transition.view-timeline.scroll-timeline.timeline-scope.view-transition.scroll-behavior.scroll-snap.scroll-margin.scroll-padding.scroll-marker.scroll-target.overscroll-behavior.anchor-.position-anchor.position-area.position-try.position-visibility.cursor$.pointer-events$.user-select$.-webkit-user-.-moz-user-.touch-action$.will-change$.resize$.caret-.interactivity$.app-region$.-webkit-app-region$.-webkit-tap-highlight.orphans$.widows$.page.break-.speak.interpolate-size$.field-sizing$.reading-flow$.reading-order$.-moz-window.-moz-force-broken.-moz-context-properties$.-moz-orient$.-webkit-line-grid.-webkit-nbsp-mode.-webkit-cursor.-webkit-touch-callout`.split(`.`)).join(`|`)+`)`),N=/(?:^|-)(?:block|inline)(?:-|$)|^border-(?:start|end)-(?:start|end)-radius$/,ee=new Set(`border-collapse border-spacing caption-side color color-scheme direction empty-cells font-family font-feature-settings font-kerning font-language-override font-optical-sizing font-palette font-size font-size-adjust font-stretch font-width font-style font-synthesis-weight font-synthesis-style font-synthesis-small-caps font-synthesis-position font-variant-alternates font-variant-caps font-variant-east-asian font-variant-emoji font-variant-ligatures font-variant-numeric font-variant-position font-variation-settings font-weight forced-color-adjust hanging-punctuation hyphenate-character hyphenate-limit-chars hyphens image-orientation image-rendering letter-spacing line-break line-height line-height-step list-style-image list-style-position list-style-type math-depth math-shift math-style overflow-wrap paint-order print-color-adjust quotes ruby-align ruby-position tab-size text-align text-align-last text-anchor text-autospace text-combine-upright text-decoration-skip-ink text-emphasis-color text-emphasis-position text-emphasis-style text-indent text-justify text-orientation text-rendering text-shadow text-size-adjust text-spacing-trim text-transform text-underline-offset text-underline-position text-wrap-mode text-wrap-style text-wrap white-space-collapse white-space visibility word-break word-spacing writing-mode fill fill-opacity fill-rule stroke stroke-dasharray stroke-dashoffset stroke-linecap stroke-linejoin stroke-miterlimit stroke-opacity stroke-width clip-rule color-interpolation color-interpolation-filters color-rendering shape-rendering marker-start marker-mid marker-end -webkit-font-smoothing -moz-osx-font-smoothing -webkit-text-fill-color -webkit-text-stroke-color -webkit-text-stroke-width -webkit-text-security -webkit-locale -webkit-rtl-ordering -webkit-text-orientation -webkit-writing-mode -webkit-line-break -webkit-border-horizontal-spacing -webkit-border-vertical-spacing -webkit-print-color-adjust -webkit-text-decorations-in-effect -webkit-text-size-adjust -webkit-hyphenate-character -webkit-text-emphasis-color -webkit-text-emphasis-position -webkit-text-emphasis-style -webkit-text-combine -webkit-ruby-position -webkit-text-zoom -webkit-box-direction -webkit-user-modify -moz-text-size-adjust -moz-tab-size -moz-box-direction -webkit-hyphens -webkit-text-underline-position -webkit-font-kerning -webkit-font-feature-settings`.split(` `)),P=/* @__PURE__ */ new Set([`border-top-color`,`border-right-color`,`border-bottom-color`,`border-left-color`,`outline-color`,`text-decoration-color`,`column-rule-color`,`-webkit-text-decoration-color`]),F=/* @__PURE__ */ new Set([`script`,`style`,`noscript`,`template`,`link`,`meta`,`title`,`head`,`base`,`source`,`track`,`param`,`datalist`]),te=/* @__PURE__ */ new Set([`area`,`br`,`col`,`embed`,`hr`,`img`,`input`,`wbr`]),ne=/^[A-Za-z_][\w.-]*$/,I=/^(?:(?:xlink|xml):)?[A-Za-z_][\w.-]*$/,L={"*":[`dir`,`lang`],input:[`type`,`placeholder`,`disabled`,`min`,`max`,`step`,`size`,`multiple`,`readonly`],textarea:[`placeholder`,`rows`,`cols`,`disabled`,`readonly`],select:[`multiple`,`size`,`disabled`],button:[`disabled`,`type`],option:[`disabled`,`label`],optgroup:[`disabled`,`label`],progress:[`value`,`max`],meter:[`value`,`min`,`max`,`low`,`high`,`optimum`],td:[`colspan`,`rowspan`],th:[`colspan`,`rowspan`],col:[`span`],colgroup:[`span`],ol:[`start`,`reversed`,`type`],li:[`value`],details:[`open`],dialog:[`open`]},R=null,z=[],B=[],V=[],H=0,U=0,re=-1,ie=-1,ae=-1,W=-1,G=[],oe=[],K={inh:[],non:[]},q=/* @__PURE__ */ new Map;function se(){if(R&&R.frame.isConnected&&R.frame.contentDocument===R.doc&&R.hidden.isConnected)return!0;if(typeof document>`u`)return!1;R?.frame.remove(),R=null,q.clear();let e=document.createElement(`iframe`);e.setAttribute(`aria-hidden`,`true`),e.setAttribute(`tabindex`,`-1`),e.setAttribute(`data-dw-skip`,``),e.style.cssText=`position:fixed;left:0;top:0;width:0;height:0;border:0;margin:0;padding:0;visibility:hidden;pointer-events:none;`,(document.body??document.documentElement).appendChild(e);let t=e.contentDocument,n=e.contentWindow;if(!t||!n)return e.remove(),!1;t.open(),t.write(`<!doctype html><html><head></head><body><div id="h" style="display:none"><svg xmlns="${j}"></svg></div></body></html>`),t.close();let r=t.getElementById(`h`);if(!r)return e.remove(),!1;if(R={frame:e,win:n,doc:t,hidden:r,svg:r.firstElementChild},!z.length){let e=t.createElement(`div`);r.appendChild(e);let i=n.getComputedStyle(e),a=[],o=[];for(let e=0;e<i.length;e++){let t=i[e];t.startsWith(`--`)||M.test(t)||N.test(t)||(ee.has(t)?a:o).push(t)}e.remove(),z=a,B=o,V=o.map(e=>P.has(e)),H=a.indexOf(`color`),U=a.indexOf(`font-family`),re=o.indexOf(`transform`),ie=o.indexOf(`transform-origin`),ae=o.indexOf(`perspective-origin`),W=o.indexOf(`appearance`),W<0&&(W=o.indexOf(`-webkit-appearance`));let s=/^border-(?:top|right|bottom|left)-(?:width|style|color)$/,c=/^background-(?:color|image)$/,l=/^padding-(?:top|right|bottom|left)$/;oe=o.map(e=>s.test(e)||c.test(e)||l.test(e)),G=o.map((e,t)=>s.test(e)||c.test(e)?t:-1).filter(e=>e>=0)}return K=ce(`div`,A,``),!0}function ce(e,t,n){let r=t===j,i=r?`svg:`+e:n?e+`:`+n:e,a=q.get(i);if(a)return a;let o=R,s;try{s=r?o.doc.createElementNS(j,e):o.doc.createElement(e)}catch{s=o.doc.createElement(`span`)}n&&s.setAttribute(`type`,n),(r&&e!==`svg`?o.svg:o.hidden).appendChild(s);let c=o.win.getComputedStyle(s),l={inh:z.map(e=>c.getPropertyValue(e)),non:B.map(e=>c.getPropertyValue(e))};return s.remove(),q.set(i,l),l}let J=/* @__PURE__ */ new Map,Y=/* @__PURE__ */ new Map;function le(e,t){if(J.size>=400){let e=J.keys().next().value;e!==void 0&&J.delete(e)}J.set(e,t)}function ue(e){return new Promise(t=>{let n=new FileReader;n.onload=()=>t(typeof n.result==`string`?n.result:null),n.onerror=()=>t(null),n.readAsDataURL(e)})}async function de(e){try{let t=new AbortController,n=setTimeout(()=>t.abort(),4e3),r=await fetch(e,{signal:t.signal});return clearTimeout(n),r.ok?await r.text():null}catch{return null}}async function X(e){try{let t=new AbortController,n=setTimeout(()=>t.abort(),4e3),r=await fetch(e,{signal:t.signal});return clearTimeout(n),r.ok?await ue(await r.blob()):null}catch{return null}}async function fe(e,t,n,r){try{let i=document.createElement(`canvas`);i.width=n,i.height=r;let a=i.getContext(`2d`);if(!a)return X(t);a.imageSmoothingQuality=`high`,a.drawImage(e,0,0,n,r);let o=await new Promise(e=>i.toBlob(e,`image/webp`,.96));if(o)return await ue(o)}catch{}return X(t)}function pe(e,t){let n=Y.get(e);return n||(n=t().catch(()=>null).then(t=>{le(e,t),Y.delete(e)}),Y.set(e,n)),n}let me=[],he=``,ge=/* @__PURE__ */ new Map,_e=e=>e.trim().replace(/^(["'])(.*)\1$/,`$2`),ve=e=>_e(e).toLowerCase(),ye=e=>e.trim().toLowerCase().replace(/\bnormal\b/g,`400`).replace(/\bbold\b/g,`700`)||`400`,be=e=>e.toLowerCase().split(`,`).map(e=>e.trim().replace(/^u\+/,``).split(`-`).map(e=>e.replace(/^0+(?=.)/,``)).join(`-`)).filter(Boolean).join(`,`)||`0-10ffff`,xe=(e,t,n,r)=>`${ve(e)}|${t.trim().toLowerCase()||`normal`}|${ye(n)}|${be(r)}`;function Se(e){let t={},n=0,r=``,i=0,a=n=>{let r=e.slice(i,n),a=r.indexOf(`:`);a>0&&(t[r.slice(0,a).trim().toLowerCase()]=r.slice(a+1).trim())};for(let t=0;t<e.length;t++){let o=e[t];r?o===`\\`?t++:o===r&&(r=``):o===`"`||o===`'`?r=o:o===`(`?n++:o===`)`?n=Math.max(0,n-1):o===`;`&&n===0&&(a(t),i=t+1)}return a(e.length),t}let Ce=[`font-style`,`font-weight`,`font-stretch`,`font-width`,`unicode-range`,`font-feature-settings`,`font-variation-settings`,`ascent-override`,`descent-override`,`line-gap-override`,`size-adjust`];function we(e,t,n){let r=/@font-face\s*\{([^}]*)\}/gi,i;for(;i=r.exec(e);){let e=Se(i[1]),r=e[`font-family`],a=e.src;if(!r||!a)continue;let o=`font-family:"${_e(r).replace(/["\\]/g,`\\$&`)}";`;for(let t of Ce)e[t]&&(o+=`${t}:${e[t]};`);n.push({family:ve(r),key:xe(r,e[`font-style`]??``,e[`font-weight`]??``,e[`unicode-range`]??``),descriptors:o,src:a,base:t})}}async function Te(){let e=Array.from(document.styleSheets),t=e.length+`|`+e.map(e=>e.href??e.ownerNode?.textContent?.length??0).join(`,`);if(t===he)return me;let n=[],r=[],i=(e,t)=>{let a=e.href??document.baseURI,o;try{o=e.cssRules}catch{if(e.href){let t=e.href,i=ge.get(t);i||ge.set(t,i=de(t)),r.push(i.then(e=>void(e&&we(e,t,n))))}return}let s=e=>{for(let r=0;r<e.length;r++){let o=e[r];if(o.constructor.name===`CSSFontFaceRule`||o.cssText.startsWith(`@font-face`))we(o.cssText,a,n);else if(o.styleSheet&&t<4)i(o.styleSheet,t+1);else if(o.cssRules&&!o.cssText.startsWith(`@keyframes`))try{s(o.cssRules)}catch{}}};s(o)};for(let t of e)i(t,0);if(document.adoptedStyleSheets)for(let e of document.adoptedStyleSheets)i(e,0);return await Promise.all(r),me=n,he=t,n}function Ee(e,t){let n=/url\(\s*(?:"([^"]*)"|'([^']*)'|([^)]*?))\s*\)(?:\s*format\(\s*["']?([\w-]+)["']?\s*\))?/g,r=null,i;for(;i=n.exec(e);){let e=i[1]??i[2]??i[3]??``,n=e;if(!e.startsWith(`data:`))try{n=new URL(e,t).href}catch{continue}let a=(i[4]??``).toLowerCase();if(a===`woff2`||/\.woff2(?:[?#]|$)/i.test(n))return{url:n,format:`woff2`};r??={url:n,format:a}}return r}async function De(e){if(!e.size||!document.fonts)return``;let t=await Te();if(!t.length)return``;let n=/* @__PURE__ */ new Set;document.fonts.forEach(e=>{e.status===`loaded`&&n.add(xe(e.family,e.style,e.weight,e.unicodeRange))});let r=t.filter(t=>e.has(t.family)&&(n.has(t.key)||!/url\(/i.test(t.src))),i=[],a=r.map(e=>{if(!/url\(/i.test(e.src))return{f:e,source:null};let t=Ee(e.src,e.base);return t&&!t.url.startsWith(`data:`)&&J.get(`u:`+t.url)===void 0&&i.push(pe(`u:`+t.url,()=>X(t.url))),{f:e,source:t}});i.length&&await Promise.all(i);let o=``;for(let{f:e,source:t}of a){if(!t){o+=`@font-face{${e.descriptors}src:${e.src};}`;continue}let n=t.url.startsWith(`data:`)?t.url:J.get(`u:`+t.url);n&&(o+=`@font-face{${e.descriptors}src:url("${n}")${t.format?` format("${t.format}")`:``};}`)}return o}let Oe=/[\u0000-\u0008\u000B\u000C\u000E-\u001F\uFFFE\uFFFF]/g,ke=e=>/[&<>\u0000-\u0008\u000B\u000C\u000E-\u001F\uFFFE\uFFFF]/.test(e)?e.replace(Oe,``).replace(/&/g,`&amp;`).replace(/</g,`&lt;`).replace(/>/g,`&gt;`):e,Z=e=>/[&<"\u0000-\u0008\u000B\u000C\u000E-\u001F\uFFFE\uFFFF]/.test(e)?e.replace(Oe,``).replace(/&/g,`&amp;`).replace(/</g,`&lt;`).replace(/"/g,`&quot;`):e;function Q(e,t,n){let r=J.get(t);return r===void 0?(e.missing.has(t)||e.missing.set(t,n),null):r}let Ae=/url\(\s*(?:"([^"]*)"|'([^']*)'|([^)]*?))\s*\)/g;function je(e,t){return e.replace(Ae,(e,n,r,i)=>{let a=n??r??i??``;if(!a||a.startsWith(`data:`)||a.startsWith(`#`))return e;let o;try{o=new URL(a,document.baseURI).href}catch{return e}let s=o.indexOf(`#`);if(s>=0&&o.slice(0,s)===location.href.split(`#`)[0])return`url("${o.slice(s)}")`;let c=Q(t,`u:`+o,()=>X(o));return c?`url("${c}")`:`none`})}function Me(e,t){for(let n of e.split(`,`))t.families.add(ve(n))}function Ne(e,t){let n=e.currentSrc||e.src;if(!n)return null;if(n.startsWith(`data:`))return n;if(!e.complete||!e.naturalWidth)return null;let r=e.naturalWidth,i=e.naturalHeight,a=Math.max(e.clientWidth,1)*t.o.scale,o=Math.max(e.clientHeight,1)*t.o.scale,s=Math.min(1,Math.max(a/r,o/i));if(s>.62||r*i<4e5||/\.svg(?:[?#]|$)/i.test(n))return Q(t,`u:`+n,()=>X(n));let c=Math.max(1,Math.ceil(r*s/16)*16),l=Math.max(1,Math.round(c*i/r));return Q(t,`i:${n}|${c}`,()=>fe(e,n,c,l))}function Pe(e){try{if(e instanceof HTMLCanvasElement)return e.width&&e.height?e.toDataURL():null;if(!e.videoWidth||e.readyState<2)return null;let t=document.createElement(`canvas`);return t.width=e.videoWidth,t.height=e.videoHeight,t.getContext(`2d`).drawImage(e,0,0),t.toDataURL(`image/jpeg`,.92)}catch{return null}}function Fe(e){if(!e)return``;let t=``;for(let n in e)t+=`${n}:${e[n]};`;return t}function Ie(e,t,n,r){let i=getComputedStyle(e,t),a=i.getPropertyValue(`content`);if(!a||a===`none`||a===`normal`||a===`-moz-alt-content`||i.getPropertyValue(`display`)===`none`)return``;let o=``,s=``;for(let e=0;e<z.length;e++){let t=i.getPropertyValue(z[e]);e===H&&(s=t),t!==n[e]&&(o+=`${z[e]}:${t};`)}let c=K.non;for(let e=0;e<B.length;e++){let t=i.getPropertyValue(B[e]);t!==c[e]&&(V[e]&&t===s||(t.indexOf(`url(`)>=0&&(t=je(t,r)),o+=`${B[e]}:${t};`))}let l=`dw`+r.classes++;return r.rules.push(`.${l}${t}{${o}}`),l}function Le(e,t,n,r,i){var a,o,s;if(e!==i.root&&(o=(a=i.o).skip)!=null&&o.call(a,e))return;let c=e.namespaceURI,l=c===j;if(!l&&c!==A)return;let u=e.localName;if(!l&&F.has(u)||!ne.test(u))return;let d=getComputedStyle(e);if(d.getPropertyValue(`display`)===`none`)return;i.nodes++;let f=``,p=null,m=!1;if(!l){if(u===`img`){let t=Ne(e,i);t&&(f+=` src="${Z(t)}"`)}else if(u===`canvas`||u===`video`){let t=Pe(e);u=`img`,t&&(f+=` src="${Z(t)}"`)}else if(u===`iframe`||u===`object`||u===`embed`||u===`audio`)u=`div`,m=!0;else if(u===`textarea`)p=e.value;else if(u===`input`){let t=e;t.type!==`file`&&(f+=` value="${Z(t.value)}"`),t.checked&&(f+=` checked=""`)}else u===`option`&&e.selected&&(f+=` selected=""`)}let h=!l&&(u===`input`||u===`button`)?(e.getAttribute(`type`)??``).toLowerCase():``,g=ce(u,c,h),_=l?g:K,v=Array(z.length),y=``,b=g.inh,x=_.inh;for(let e=0;e<z.length;e++){let n=d.getPropertyValue(z[e]);v[e]=n,(t===null||b[e]!==x[e]||n!==t[e])&&(y+=`${z[e]}:${n};`)}let S=v[H];(t===null||v[U]!==t[U])&&Me(v[U],i);let C=g.non,w=_.non,T=!r&&d.getPropertyValue(`transform`)===`none`&&(d.getPropertyValue(`translate`)||`none`)===`none`&&(d.getPropertyValue(`rotate`)||`none`)===`none`&&(d.getPropertyValue(`scale`)||`none`)===`none`&&(d.getPropertyValue(`offset-path`)||`none`)===`none`,E=!1;if(!l&&W>=0&&C[W]!==`none`)for(let e=0;e<G.length;e++){let t=G[e];if(d.getPropertyValue(B[t])!==C[t]){E=!0;break}}for(let e=0;e<B.length;e++){let t=d.getPropertyValue(B[e]),n=w[e],a=C[e]===n&&!(E&&oe[e]);if(e===re&&r)t=t===`none`?r:`${r} ${t}`;else if(a&&(t===n||V[e]&&t===S||e===ie&&T||e===ae&&d.getPropertyValue(`perspective`)===`none`))continue;t.indexOf(`url(`)>=0&&(t=je(t,i)),y+=`${B[e]}:${t};`}y+=Fe((s=i.o).force?.call(s,e));let D=Ie(e,`::before`,v,i),O=Ie(e,`::after`,v,i);if(l){let t=e.attributes;for(let e=0;e<t.length;e++){let{name:n,value:r}=t[e];if(n===`style`||n===`class`||n===`xmlns`||n.startsWith(`on`)||n.startsWith(`xmlns:`)||!I.test(n))continue;let a=r;if((n===`href`||n===`xlink:href`)&&a&&!a.startsWith(`#`)&&!a.startsWith(`data:`)){let e=a;try{e=new URL(a,document.baseURI).href}catch{continue}let t=Q(i,`u:`+e,()=>X(e));if(!t)continue;a=t}f+=` ${n}="${Z(a)}"`}}else{for(let t of L[`*`]){let n=e.getAttribute(t);n!==null&&(f+=` ${t}="${Z(n)}"`)}let t=L[u];if(t)for(let n of t){let t=e.getAttribute(n);t!==null&&(f+=` ${n}="${Z(t)}"`)}}let k=D&&O?`${D} ${O}`:D||O,M=`<${u}${c===n?``:` xmlns="${c}"`}${k?` class="${k}"`:``} style="${Z(y)}"${f}`;if(!l&&te.has(u))i.out.push(M+`/>`);else{if(i.out.push(M+`>`),p!==null)i.out.push(ke(p));else if(!m){let t=e.scrollLeft,n=e.scrollTop,r=t||n?`translate(${-t}px,${-n}px)`:``,a=e.shadowRoot,o=a?a.childNodes:e.childNodes;if(!l&&u===`slot`){let t=e.assignedNodes({flatten:!0});t.length&&(o=t)}for(let e=0;e<o.length;e++){let t=o[e];t.nodeType===1?Le(t,v,c,r,i):t.nodeType===3&&i.out.push(ke(t.data))}}i.out.push(`</${u}>`)}}function Re(e,t){let n={o:t,root:e,out:[],rules:[],classes:0,nodes:0,missing:/* @__PURE__ */ new Map,families:/* @__PURE__ */ new Set};return Le(e,null,A,``,n),n}let ze={"%":`%25`,"#":`%23`,"\n":`%0A`,"\r":`%0D`,"	":`%09`};function Be(e){return new Promise((t,n)=>{let r=new Image;r.onload=()=>t(r),r.onerror=()=>n(/* @__PURE__ */ Error(`distortion-waves: the snapshot would not load`)),r.src=`data:image/svg+xml;charset=utf-8,`+e.replace(/[%#\n\r\t]/g,e=>ze[e])})}function Ve(e){return!e||e===`transparent`||/(?:,|\/)\s*0(?:\.0+)?%?\s*\)$/.test(e)}function He(e){for(let t=e.parentElement;t;t=t.parentElement){let e=getComputedStyle(t).backgroundColor;if(!Ve(e))return e}return`#fff`}let Ue=typeof navigator<`u`&&/AppleWebKit/.test(navigator.userAgent)&&!/Chrome|Chromium|Edg\//.test(navigator.userAgent),We=typeof CSS<`u`&&typeof CSS.supports==`function`&&CSS.supports(`zoom`,`2`)&&!(typeof navigator<`u`&&/Firefox\//.test(navigator.userAgent));async function Ge(e,t){if(!se())throw Error(`distortion-waves: no document to read styles in`);let n=performance.now(),r=Re(e,t),i=performance.now()-n;if(r.missing.size){await Promise.all(Array.from(r.missing,([e,t])=>pe(e,t)));let n=performance.now();r=Re(e,t),i+=performance.now()-n}let a=await De(r.families),o=performance.now(),s=+t.width.toFixed(3),c=+t.height.toFixed(3),l=Math.max(1,Math.round(t.width*t.scale)),u=Math.max(1,Math.round(t.height*t.scale)),d=a.length>0||r.out.some(e=>e.indexOf(`data:`)>=0),f=`<style>${ke(a+r.rules.join(``))}</style>`+r.out.join(``),p=We&&t.scale!==1?`<svg xmlns="${j}" xmlns:xlink="http://www.w3.org/1999/xlink" width="${l}" height="${u}" viewBox="0 0 ${l} ${u}"><foreignObject x="0" y="0" width="${l}" height="${u}"><div xmlns="${A}" style="position:relative;width:${l}px;height:${u}px;overflow:hidden;"><div style="position:relative;width:${s}px;height:${c}px;overflow:hidden;zoom:${+t.scale.toFixed(4)};">`+f+`</div></div></foreignObject></svg>`:`<svg xmlns="${j}" xmlns:xlink="http://www.w3.org/1999/xlink" width="${s}" height="${c}" viewBox="0 0 ${s} ${c}"><foreignObject x="0" y="0" width="${s}" height="${c}"><div xmlns="${A}" style="position:relative;width:${s}px;height:${c}px;overflow:hidden;">`+f+`</div></foreignObject></svg>`,m=await Be(p);try{await m.decode()}catch{}Ue&&d&&await new Promise(e=>setTimeout(e,60));let h=t.into??document.createElement(`canvas`);(h.width!==l||h.height!==u)&&(h.width=l,h.height=u);let g=h.getContext(`2d`,{alpha:!1});if(!g)throw Error(`distortion-waves: no 2D canvas`);return g.setTransform(1,0,0,1,0,0),g.fillStyle=`#fff`,g.fillRect(0,0,l,u),g.fillStyle=t.background,g.fillRect(0,0,l,u),g.drawImage(m,0,0,l,u),{canvas:h,walk:i,raster:performance.now()-o,nodes:r.nodes,size:p.length}}function Ke(){he=``}let qe=s(.22,1,.36,1),Je=e=>e,Ye=(e,t,n)=>Math.min(Math.max(e,t),n),$=e=>parseFloat(e)||0,Xe=e=>{let t=window;typeof t.requestIdleCallback==`function`?t.requestIdleCallback(e,{timeout:600}):window.setTimeout(e,1)},Ze=/* @__PURE__ */ new Map;function Qe(e,n){if(!e)return n;if(typeof e!=`string`)return e;if(e in t)return t[e];if(!/^#?[0-9a-f]{6}$/i.test(e))return n;let a=e.replace(`#`,``).toLowerCase(),o=Ze.get(a);return o||(o=r(i(a)),Ze.set(a,o)),o}function $e(e,t){if(e===t)return!0;if(!e||!t)return!1;let n=Object.keys(e);if(n.length!==Object.keys(t).length)return!1;let r=e,i=t;for(let e of n)if(r[e]!==i[e])return!1;return!0}let et=[`content`],tt=[`content`,`revealed`],nt=()=>({canvas:null,ready:!1,stale:!0,busy:!1,dirty:0,cost:0,last:0,began:0,broken:!1,nodes:0,size:0,walk:0,raster:0,count:0});function rt(e,t,n){e.style.opacity=t>=1?``:String(Math.max(t,0)),e.style.pointerEvents=n?``:`none`,e.toggleAttribute(`inert`,!n),n?e.removeAttribute(`aria-hidden`):e.setAttribute(`aria-hidden`,`true`)}return e.WaveController=class{constructor(e,t,n=null){this.opts={},this.first=!0,this.destroyed=!1,this.canvas=null,this.renderer=null,this.failed=!1,this.positioned=!1,this.geom=null,this.geomDirty=!0,this.epoch=0,this.style=a(`vertical`),this.styleDirty=!0,this.total=o(this.style),this.particles=[],this.particlesKey=``,this.dots={data:/* @__PURE__ */ new Float32Array,count:0},this.front=m(),this.probe=m(),this.spot={x:0,y:0,a:0},this.frame={floor:0,gain:0,round:!0,same:!0},this.patch=null,this.primed=!1,this.slots={content:nt(),revealed:nt()},this.waiting={content:!1,revealed:!1},this.p=0,this.run=null,this.runAt=0,this.raf=0,this.scrubbing=!1,this.fading=!1,this.mode=null,this.lensAt=null,this.lastProp=void 0,this.shown=NaN,this.srcEl=null,this.srcCss={x:0,y:0,w:1,h:1},this.focusCss=null,this.src={x:0,y:0,w:1,h:1},this.focus=null,this.held=!1,this.playOpts=null,this.launchAt=0,this.clearAt=1,this.press=null,this.pointerInside=!1,this.focusInside=!1,this.refreshTimer=0,this.releaseTimer=0,this.abort=new AbortController,this.still=null,this.lastGain=0,this.lastFloor=0,this.lastDraw=0,this.tick=e=>{this.raf=0;let t=this.run;if(!t){this.scrubbing&&this.paint(e);return}t.t0<0&&(t.t0=e);let n=t.dur>0?(e-t.t0)/t.dur:1;n>=1?this.finish():(this.p=t.from+(t.to-t.from)*t.ease(n),this.paint(e),this.raf=requestAnimationFrame(this.tick))},this.root=e,this.a=t,this.b=n,getComputedStyle(e).position===`static`&&(e.style.position=`relative`,this.positioned=!0),this.still=typeof matchMedia==`function`?matchMedia(`(prefers-reduced-motion: reduce)`):null,this.observer=new MutationObserver(e=>this.onMutations(e)),this.observer.observe(e,{subtree:!0,childList:!0,attributes:!0,characterData:!0}),this.resizer=new ResizeObserver(()=>this.onResize()),this.resizer.observe(e),this.listen()}update(e){if(this.destroyed)return;let t=this.opts;this.opts=e;let n=this.first;this.first=!1,(n||t.type!==e.type||t.palette!==e.palette||!$e(t.waveStyle,e.waveStyle))&&(this.styleDirty=!0),(n||t.scale!==e.scale||t.resolution!==e.resolution||t.cornerRadius!==e.cornerRadius)&&(this.geomDirty=!0);let r=e.revealed,i=r!==void 0&&r!==this.lastProp;r!==void 0&&(this.lastProp=r),e.scrub==null?this.scrubbing?(this.scrubbing=!1,this.go(r??this.p>=.5?1:0)):n?(this.p=+!!r,this.held=!1,this.show(this.p),e.prewarm!==!1&&this.warm()):i?this.go(+!!r):(this.styleDirty||this.geomDirty)&&!this.run&&this.p>0&&this.p<1&&this.invalidate():this.scrubTo(e.scrub)}setRevealedLayer(e){var t;e!==this.b&&(this.b=e,this.slots.revealed=nt(),(t=this.renderer)==null||t.clearScreen(`revealed`),this.shown=NaN,!this.run&&!this.scrubbing&&this.show(+(this.p>=1)))}play(e){this.destroyed||(this.halt(),this.scrubbing=!1,this.p=0,this.held=!1,this.show(0),this.playOpts=e??null,this.go(1))}reverse(){this.destroyed||(this.scrubbing=!1,this.go(0))}reset(){var e;this.destroyed||(this.halt(),this.scrubbing=!1,this.p=0,this.held=!1,this.mode=null,(e=this.renderer)==null||e.clear(),this.canvas&&(this.canvas.style.display=`none`),this.show(0),this.rest())}async prepare(){this.destroyed||this.opts.capture===!1||this.motionless()||!this.ensureRenderer()||(this.flush(),await Promise.all(this.needed().map(e=>this.fresh(e)?void 0:this.capture(e))))}get debug(){let e=e=>({ready:e.ready,stale:e.stale,busy:e.busy,cost:e.cost,walk:e.walk,raster:e.raster,nodes:e.nodes,size:e.size,count:e.count});return{progress:this.p,running:!!this.run,mode:this.fading?`fade`:this.mode,gain:this.lastGain,floor:this.lastFloor,draw:this.lastDraw,clearAt:this.clearAt,duration:this.total,geometry:this.geom,source:this.src,webgl:!!this.renderer&&!this.renderer.lost,content:e(this.slots.content),revealed:e(this.slots.revealed)}}destroy(){this.destroyed||(this.destroyed=!0,this.halt(),clearTimeout(this.refreshTimer),clearTimeout(this.releaseTimer),this.abort.abort(),this.observer.disconnect(),this.resizer.disconnect(),this.dropRenderer(),this.positioned&&(this.root.style.position=``))}measure(){var e;this.geomDirty=!1;let t=this.root,n=t.getBoundingClientRect(),r=getComputedStyle(t),i=t.offsetWidth,a=i>0&&n.width>0?n.width/i:1;(!(a>0)||Math.abs(a-1)<.01)&&(a=1);let o=$(r.borderLeftWidth),s=$(r.borderTopWidth),c=$(r.borderRightWidth),l=$(r.borderBottomWidth),u=n.width/a,d=n.height/a,f=Math.max(u-o-c,1),p=Math.max(d-s-l,1),m=Math.min(u,d)/2,h=(e,t)=>{let n=e.split(` `)[0],r=parseFloat(n)||0;return Math.max(Math.min(n.endsWith(`%`)?r/100*u:r,m)-t,0)},g=h(r.borderTopLeftRadius,o),_=h(r.borderTopRightRadius,c),v=h(r.borderBottomRightRadius,c),y=h(r.borderBottomLeftRadius,o),b=this.opts.cornerRadius,x=b!=null&&b>=0?b:Math.max(g,_,v,y),S=b!=null&&b>=0&&g+_+v+y===0?`${b}px`:`${g}px ${_}px ${v}px ${y}px`,C=this.opts.scale??`auto`,w=typeof C==`number`&&C>0?C:Ye(Math.sqrt(f*p/334836),.6,2.2),T=this.renderer?.maxTextureSize||4096,E=this.opts.resolution&&this.opts.resolution>0?this.opts.resolution:(window.devicePixelRatio||1)*a,D=Math.min(E,Math.sqrt(9e6/(f*p)),T/f,T/p),O=Math.max(1,Math.round(f*D)),k=Math.max(1,Math.round(p*D)),A=this.geom,j=!A||A.W!==O||A.H!==k||A.w!==f||A.h!==p||A.bl!==o||A.bt!==s,M=!A||A.k!==w||A.radius!==x;this.geom={w:f,h:p,bw:u,bh:d,bl:o,bt:s,anc:a,k:w,vw:f/w,vh:p/w,bs:D,W:O,H:k,radius:x,radii:S};let N=this.canvas;if(N&&((N.width!==O||N.height!==k)&&(N.width=O,N.height=k),N.style.borderRadius!==S&&(N.style.borderRadius=S)),j&&(this.epoch++,this.slots.content.stale=!0,this.slots.revealed.stale=!0),(j||M||this.styleDirty)&&(this.restyle(),this.run||this.scrubbing)){if((e=this.srcEl)!=null&&e.isConnected){let e=this.srcEl.getBoundingClientRect();e.width>0&&e.height>0&&(this.srcCss=this.local(e))}this.retime()}}local(e){let t=this.geom,n=this.root.getBoundingClientRect();return{x:(e.left-n.left)/t.anc-t.bl,y:(e.top-n.top)/t.anc-t.bt,w:e.width/t.anc,h:e.height/t.anc}}restyle(){let e=this.geom;if(!e)return;this.styleDirty=!1;let t=this.opts,n=a(t.type??`vertical`),r=t.waveStyle;if(r){let e=n,t=r;for(let n in t){let r=t[n];n!==`palette`&&n!==`type`&&n!==`cornerRadius`&&typeof r==`number`&&isFinite(r)&&(e[n]=r)}}n.palette=Qe(t.palette??r?.palette,n.palette),n.cornerRadius=e.radius/e.k;let i=Math.sqrt(e.k);n.hairlineWidth/=i,n.particleSize/=i,this.style=n,this.total=o(n);let s=`${Math.round(n.particleCount)}|${n.particleSize}|${n.particleLife}`;s!==this.particlesKey&&(this.particlesKey=s,this.particles=b(n),this.dots.data.length<this.particles.length*3&&(this.dots={data:new Float32Array(this.particles.length*3),count:0}))}aim(e){var t;let n=this.opts,r=this.playOpts?.source??n.source;if(e===0&&this.held&&r==null)return;let i=this.geom,a=performance.now(),o=this.press&&a-this.press.t<2e3?this.press:null,s=null,c=null;if(r&&typeof r.getBoundingClientRect==`function`?s=r:r&&`current`in r?s=r.current:r&&(c=r),!s&&!c){if((t=o?.el)!=null&&t.isConnected)s=o.el;else if(!o){let e=document.activeElement;e&&e!==this.root&&this.root.contains(e)&&(s=e)}}if(s){let e=s.getBoundingClientRect();e.width>0&&e.height>0?c=this.local(e):s=null}let l=n.type??`vertical`,u=o?this.local({left:o.x,top:o.y,width:0,height:0}):null,d=null,f=this.playOpts&&`focus`in this.playOpts?this.playOpts.focus:n.focus;if(f===void 0?u&&(!s||s===o.el)&&(d={x:u.x,y:u.y}):d=f,!c){let e=i.k;if(l===`center`){let t=u??{x:i.w/2,y:i.h/2};c={x:t.x-29*e,y:t.y-29*e,w:58*e,h:58*e}}else if(l===`horizontal`){let t=Math.min(i.h*.5,240*e);c={x:-20*e,y:(i.h-t)/2,w:40*e,h:t}}else{let t=Math.min(i.w-48*e,345*e);c={x:(i.w-t)/2,y:i.h-82*e,w:t,h:58*e}}}this.srcEl=s,this.srcCss=c,this.focusCss=d}retime(){let e=this.geom,t=this.style,n=e.k,r=this.srcCss;this.src={x:r.x/n,y:r.y/n,w:r.w/n,h:r.h/n},this.focus=this.focusCss?{x:this.focusCss.x/n,y:this.focusCss.y/n}:null,this.total=o(t),this.launchAt=t.anticipation/this.total;let i=n=>h(n,this.src,e.vw,e.vh,t,this.focus,this.probe).hasCleared;if(!i(1)){this.clearAt=1;return}let a=this.launchAt,s=1;for(let e=0;e<22;e++){let e=(a+s)/2;i(e)?s=e:a=e}this.clearAt=s}motionless(){var e;let t=this.opts.reducedMotion??`system`;return t===`always`||t===`system`&&!!((e=this.still)!=null&&e.matches)}needed(){return this.b?tt:et}fresh(e){let t=this.slots[e];return t.ready&&!t.stale}halt(){cancelAnimationFrame(this.raf),this.raf=0,this.run=null,this.fading=!1,this.playOpts=this.playOpts&&null}go(e){var t;if(this.destroyed)return;clearTimeout(this.refreshTimer),clearTimeout(this.releaseTimer),this.flush();let n=!this.run&&(this.p<=0||this.p>=1);if(n&&this.p===e){this.playOpts=null;return}if(cancelAnimationFrame(this.raf),this.raf=0,this.motionless()||!this.ensureRenderer()){(t=this.renderer)==null||t.clear(),this.canvas&&(this.canvas.style.display=`none`),this.fading=!0,this.mode=null,this.run={from:this.p,to:e,t0:-1,dur:300*Math.abs(e-this.p),ease:Je},this.raf=requestAnimationFrame(this.tick);return}this.fading=!1,this.measure(),(n||this.geomDirty)&&(this.aim(e),this.mode=null),this.retime(),this.playOpts=null;let r=this.total;if(this.run={from:this.p,to:e,t0:-1,dur:(e===1?r:r/Math.max(this.style.returnSpeed,.05))*1e3,ease:e===1?Je:qe},n){let e=this.opts.capture!==!1;this.runAt=performance.now();let t=e;for(let n of this.needed()){let r=this.fresh(n);this.waiting[n]=e&&!r,r||(t=!1,e&&!this.slots[n].busy&&this.capture(n))}this.lensAt=t?-1/0:null}this.canvas.style.display=`block`,this.raf=requestAnimationFrame(this.tick)}paint(e){if(this.fading||!this.renderer||this.renderer.lost){this.show(this.p);return}let t=performance.now();this.draw(e),this.lastDraw=performance.now()-t}invalidate(){!this.raf&&!this.destroyed&&(this.raf=requestAnimationFrame(this.tick))}finish(){var e,t;let n=this.run.to;this.run=null,this.p=n,this.fading=!1,this.mode=null,this.lensAt=null,this.waiting.content=this.waiting.revealed=!1,this.lastGain=this.lastFloor=0,this.held=n===1,this.renderer&&!this.renderer.lost&&this.renderer.clear(),this.canvas&&(this.canvas.style.display=`none`),this.show(n),this.rest(),(t=(e=this.opts).onFinish)==null||t.call(e,n===1)}scrubTo(e){let t=Ye(e,0,1);if(!this.scrubbing){let e=!this.run&&(this.p<=0||this.p>=1);if(this.halt(),this.scrubbing=!0,clearTimeout(this.refreshTimer),clearTimeout(this.releaseTimer),this.flush(),this.motionless()||!this.ensureRenderer())this.fading=!0;else{if(this.measure(),e&&(this.aim(1),this.mode=null),this.retime(),this.waiting.content=this.waiting.revealed=!1,this.lensAt=-1/0,this.opts.capture!==!1)for(let e of this.needed())!this.fresh(e)&&!this.slots[e].busy&&this.capture(e);this.canvas.style.display=`block`}}t===this.p&&this.shown===this.shown&&!this.styleDirty&&!this.geomDirty||(this.p=t,this.invalidate())}draw(e){let t=this.renderer;this.geomDirty?this.measure():this.styleDirty&&(this.restyle(),this.retime());let n=this.geom,r=this.style,i=this.p;if(i<=0||i>=1){t.clear(),this.lastGain=this.lastFloor=0,this.show(+(i>=1));return}let a=!!this.b,o=h(i,this.src,n.vw,n.vh,r,this.focus,this.front),s=this.slots.content,c=this.slots.revealed,l=this.opts.capture!==!1,u=l&&s.ready&&!this.waiting.content&&(!a||c.ready&&!this.waiting.revealed),d=0;u&&(this.lensAt===null&&(this.lensAt=e),d=this.scrubbing||this.lensAt===-1/0?1:p(0,150,e-this.lensAt));let f=0,m=!0,g=u,_=.12/this.total;a&&(!this.scrubbing&&this.mode===null&&i>this.launchAt&&i<this.clearAt+_&&(this.mode=u?`lens`:`plain`),!this.scrubbing&&this.mode!==null&&(g=this.mode===`lens`),g?(m=!1,i>=this.clearAt?(this.show(1),f=1-p(this.clearAt,this.clearAt+_,i)):this.show(0)):(d=0,this.show(o.hasCleared?1:o.launched?p(.08,.7,o.moved):0))),this.lastGain=d,this.lastFloor=f,t.setSize(n.vw,n.vh),t.setBlur(r.blur);let y=v(i*this.total,n.vw,n.vh,r.cornerRadius,r.rimPulse),b=this.dots,S=0;if(o.time>0){let e=this.src,t=this.particles,n=this.spot;for(let i=0;i<t.length;i++){let a=t[i];x(a,o,e,r,n),!(n.a<=.002)&&(b.data[S*3]=n.x,b.data[S*3+1]=n.y,b.data[S*3+2]=Math.floor(a.size*10)+Math.min(n.a,.999),S++)}}b.count=S;let C=this.frame;C.floor=f,C.gain=d,C.same=m,u&&this.patchLive(),t.render(o,r,y,b,C),l&&this.chase(e,o,d>0&&(o.energy>0||o.gravity>0)||f>0||a&&g&&o.launched&&i<this.clearAt+_)}patchLive(){let e=this.renderer,t=this.geom;if(!e||!t)return;let n=this.root.querySelectorAll(`canvas[data-dw-live]`);if(!n.length)return;let r=!1,i=!1;for(let a=0;a<n.length;a++){let o=n[a],s=this.a.contains(o)?`content`:this.b&&this.b.contains(o)?`revealed`:null;if(!s||!o.width||!o.height)continue;let c=this.slots[s].canvas;if(!c||!e.has(s))continue;let l=this.local(o.getBoundingClientRect()),u=t.bs,d=l.x*u,f=l.y*u,p=Math.max(0,Math.floor(d)),m=Math.max(0,Math.floor(f)),h=Math.min(c.width,Math.ceil(d+l.w*u)),g=Math.min(c.height,Math.ceil(f+l.h*u));if(h<=p||g<=m)continue;let _=h-p,v=g-m,y=this.patch;y||=this.patch=document.createElement(`canvas`),(y.width!==_||y.height!==v)&&(y.width=_,y.height=v);let b=y.getContext(`2d`);if(!b)return;b.setTransform(1,0,0,1,0,0),b.globalCompositeOperation=`copy`,b.drawImage(c,p,m,_,v,0,0,_,v),b.globalCompositeOperation=`source-over`,b.drawImage(o,0,0,o.width,o.height,d-p,f-m,l.w*u,l.h*u),e.patchScreen(s,y,p,m),s===`content`?r=!0:i=!0}r&&e.reblur(`content`),i&&e.reblur(`revealed`)}chase(e,t,n){let r=this.opts.live??!0,i=this.needed();for(let t=0;t<i.length;t++){let a=i[t],o=this.slots[a];if(!(o.busy||o.broken)){if(this.waiting[a]||!o.ready){this.capture(a);continue}if(r===!1||!n||this.scrubbing){this.scrubbing&&o.stale&&this.capture(a);continue}e-o.last<Math.max(90,o.cost*6)||(!o.stale&&r===`animations`&&this.animating(a)&&(o.stale=!0),o.stale&&this.capture(a))}}}animating(e){let t=e===`content`?this.a:this.b;return!t||typeof t.getAnimations!=`function`?!1:t.getAnimations({subtree:!0}).some(e=>e.playState===`running`)}show(e){if(e===this.shown)return;this.shown=e;let t=this.b;if(!t)rt(this.a,1,!0);else{let n=e>.5;rt(this.a,e>=1?0:1,!n),rt(t,e,n)}this.flush()}ensureRenderer(){if(this.renderer)return this.renderer.lost?null:this.renderer;if(this.failed||this.destroyed)return null;let e=document.createElement(`canvas`);e.setAttribute(`data-dw-skip`,``),e.setAttribute(`aria-hidden`,`true`);let t=e.style;t.position=`absolute`,t.left=t.top=`0`,t.width=t.height=`100%`,t.pointerEvents=`none`,t.zIndex=`1`,t.display=`none`;let n=new k(e,{alpha:!0});if(!n.ok)return this.failed=!0,null;let r={signal:this.abort.signal};return e.addEventListener(`webglcontextlost`,e=>{e.preventDefault(),this.slots.content.ready=this.slots.revealed.ready=!1,this.run&&this.finish()},r),e.addEventListener(`webglcontextrestored`,()=>{this.destroyed||this.canvas!==e||(this.renderer=new k(e,{alpha:!0}),this.primed=!1,this.slots.content.stale=this.slots.revealed.stale=!0,this.scheduleRefresh(!0))},r),this.root.appendChild(e),this.canvas=e,this.renderer=n,this.primed=!1,this.slots.content.ready=this.slots.revealed.ready=!1,this.geomDirty=!0,this.flush(),n}dropRenderer(){var e;let t=this.renderer,n=this.canvas;this.renderer=null,this.canvas=null;for(let e of[`content`,`revealed`]){let t=this.slots[e];t.ready=!1,t.stale=!0,t.canvas=null}t!=null&&t.ok&&(t.dispose(),(e=(n?.getContext(`webgl2`))?.getExtension(`WEBGL_lose_context`))==null||e.loseContext()),n?.remove(),this.destroyed||this.flush()}async capture(e){let t=this.slots[e],n=e===`content`?this.a:this.b,r=this.renderer;if(t.busy||this.destroyed||!n||!r||r.lost)return;this.flush(),(this.geomDirty||!this.geom)&&this.measure();let i=this.geom,a=this.root,o=this.canvas,s=e===`content`?this.b:this.a,c=t.dirty,l=this.epoch,u=performance.now();t.busy=!0,t.began=u;let d=!1;try{let u=e=>e===o||e===s||e.hasAttribute(`data-dw-skip`)||e.hasAttribute(`data-dw-live`),f=He(a),p,m=this.opts.capture;if(typeof m==`function`)p=await m({element:a,slot:e,width:i.w,height:i.h,scale:i.bs,background:f,ignore:u});else{let e={"border-radius":`0`,position:`absolute`,left:`${-i.bl}px`,top:`${-i.bt}px`,right:`auto`,bottom:`auto`,margin:`0`,transform:`none`,translate:`none`,rotate:`none`,scale:`none`,opacity:`1`,visibility:`visible`,width:`${i.bw}px`,height:`${i.bh}px`,"box-sizing":`border-box`,"min-width":`0`,"min-height":`0`,"max-width":`none`,"max-height":`none`},r={opacity:`1`,visibility:`visible`},o=await Ge(a,{width:i.w,height:i.h,scale:i.bs,background:f,skip:u,force:t=>t===a?e:t===n?r:void 0,into:t.canvas??void 0});t.canvas=o.canvas,t.walk=o.walk,t.raster=o.raster,t.nodes=o.nodes,t.size=o.size,p=o.canvas}if(this.destroyed||this.renderer!==r||r.lost||l!==this.epoch)return;r.setScreen(p,i.vw,i.vh,this.style.blur,e),t.ready=!0,t.stale=t.dirty!==c,t.broken=!1,t.count++,d=!0}catch(e){t.broken=!0,typeof console<`u`&&console.warn(`distortion-waves: could not picture the element; the wave runs without its lens.`,e)}finally{t.busy=!1,t.last=performance.now(),t.cost=t.last-u}this.destroyed||(d&&(u>=this.runAt||!t.stale)&&(this.waiting[e]=!1),t.broken&&(this.waiting[e]=!1),this.scrubbing?this.invalidate():this.run||(d&&this.prime(),this.scheduleRefresh()))}prime(){let e=this.renderer,t=this.geom;if(this.primed||!e||e.lost||!t)return;let n=this.needed();for(let e=0;e<n.length;e++)if(!this.slots[n[e]].ready)return;this.primed=!0;let r=this.style,i=Math.min(t.vw,t.vh)/4,a={x:(t.vw-i)/2,y:(t.vh-i)/2,w:i,h:i},s=h((r.anticipation+r.travel*.1)/o(r),a,t.vw,t.vh,r,null,this.probe),c=this.dots.data.length>=3?this.dots:null;c&&(c.data[0]=t.vw/2,c.data[1]=t.vh/2,c.data[2]=10.5,c.count=1),e.setSize(t.vw,t.vh),e.setBlur(r.blur),e.prime(s,r,v(0,t.vw,t.vh,r.cornerRadius,r.rimPulse),c,{floor:0,gain:1,round:!0,same:!this.b}),c&&(c.count=0)}warm(){this.opts.capture!==!1&&Xe(()=>{this.destroyed||this.run||this.scrubbing||this.motionless()||!this.ensureRenderer()||(this.refresh(),this.rest())})}refresh(){if(!(this.destroyed||this.run||this.scrubbing||this.opts.capture===!1||!this.renderer||this.renderer.lost)){this.flush();for(let e of this.needed()){let t=this.slots[e];this.fresh(e)||t.busy||t.broken||this.capture(e)}}}scheduleRefresh(e=!1){if(this.destroyed||this.run||this.scrubbing||this.opts.capture===!1||!this.renderer||this.renderer.lost||!e&&!this.pointerInside&&!this.focusInside||this.fresh(`content`)&&(!this.b||this.fresh(`revealed`)))return;clearTimeout(this.refreshTimer);let t=Math.max(this.slots.content.cost,this.slots.revealed.cost);this.refreshTimer=window.setTimeout(()=>Xe(()=>this.refresh()),Math.max(140,t*8))}rest(){this.destroyed||(this.scheduleRefresh(),clearTimeout(this.releaseTimer),!(this.pointerInside||this.focusInside||!this.renderer)&&(this.releaseTimer=window.setTimeout(()=>{this.destroyed||this.run||this.scrubbing||this.pointerInside||this.focusInside||this.dropRenderer()},3e4)))}mark(e){if(e&&e!==this.root){let t=e.nodeType===1?e:e.parentElement,n=t&&typeof t.closest==`function`?t.closest(`[data-dw-skip],canvas[data-dw-live]`):null;if(n&&this.root.contains(n))return!1}let t=this.slots.content,n=this.slots.revealed,r=!!e&&this.a.contains(e);return!r&&e&&this.b&&this.b.contains(e)||(t.dirty++,t.stale=!0,t.broken=!1),r||(n.dirty++,n.stale=!0,n.broken=!1),!0}onMutations(e){let t=!1;for(let n of e){let e=n.target;if(e!==this.canvas){if(n.type===`attributes`){if((e===this.a||e===this.b)&&(n.attributeName===`style`||n.attributeName===`inert`||n.attributeName===`aria-hidden`))continue}else if(n.type===`childList`&&e===this.root){let e=!0;for(let t of[n.addedNodes,n.removedNodes])for(let n=0;n<t.length;n++){let r=t[n];r.nodeType===1&&r.hasAttribute(`data-dw-skip`)||(e=!1)}if(e)continue}this.mark(e)&&(t=!0)}}t&&this.scheduleRefresh()}flush(){let e=this.observer.takeRecords();e.length&&this.onMutations(e)}onResize(){let e=this.geom;this.geomDirty=!0,e&&(this.scrubbing?this.invalidate():this.run||this.scheduleRefresh(!0))}listen(){var e;let t=this.root,n={signal:this.abort.signal,passive:!0},r={...n,capture:!0},i=e=>{this.mark(e.target)&&this.scheduleRefresh()};t.addEventListener(`pointerdown`,e=>{let n=e.target,r=n&&typeof n.closest==`function`?n.closest(`button, a[href], [role=button], input, select, textarea, summary, label, [data-wave-source]`):null;this.press={el:r&&t.contains(r)?r:null,x:e.clientX,y:e.clientY,t:performance.now()}},r),t.addEventListener(`pointerenter`,()=>{this.pointerInside=!0,clearTimeout(this.releaseTimer),!this.renderer&&!this.run&&this.opts.capture!==!1?this.warm():this.scheduleRefresh()},n),t.addEventListener(`pointerleave`,()=>{this.pointerInside=!1,!this.run&&!this.scrubbing&&this.rest()},n),t.addEventListener(`pointerover`,i,n),t.addEventListener(`pointerout`,i,n),t.addEventListener(`focusin`,e=>{this.focusInside=!0,clearTimeout(this.releaseTimer),i(e)},n),t.addEventListener(`focusout`,e=>{let n=e.relatedTarget;this.focusInside=!!n&&t.contains(n),i(e),this.focusInside||this.run||this.scrubbing||this.rest()},n);for(let e of[`input`,`change`,`transitionend`,`animationend`])t.addEventListener(e,i,n);t.addEventListener(`scroll`,i,r),t.addEventListener(`load`,e=>{this.mark(e.target),this.scheduleRefresh(!0)},r);let a=document.fonts;(e=a?.addEventListener)==null||e.call(a,`loadingdone`,()=>{Ke(),this.mark(null),this.scheduleRefresh(!0)},n)}},e})({});
