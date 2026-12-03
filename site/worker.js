// wav0.app: landing page for wav0 Studio. Set DOWNLOAD_URL once the signed macOS build is published.
const DOWNLOAD_URL = "https://github.com/op0ai/wav0/releases/download/studio-v0.1.0/wav0-Studio-v0.1.0-macos.zip";
const SOURCE_URL = "https://github.com/op0ai/wav0/tree/studio";

const MARK = (s) => `<svg width="${s}" height="${s}" viewBox="0 0 64 64" aria-hidden="true"><ellipse cx="32" cy="32" rx="17" ry="23" fill="none" stroke="currentColor" stroke-width="5"/><path d="M18 32h6l3-10 5 20 5-15 3 5h6" fill="none" stroke="currentColor" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round"/></svg>`;

const CSS = `
:root{--bg:#070b14;--ink:#e6ecf7;--sub:rgba(230,236,247,.62);--line:rgba(160,190,255,.13);--card:rgba(14,24,42,.72);--cool:#6aa3ff;--violet:#a58bff;--warm:#ffb067}
*{box-sizing:border-box;margin:0;min-width:0}
html{scroll-behavior:smooth}
body{background:var(--bg);color:var(--ink);font:300 16px/1.6 "Geist",ui-sans-serif,system-ui,-apple-system,sans-serif;-webkit-font-smoothing:antialiased;overflow-x:clip}
a{color:inherit;text-decoration:none}
.mono{font-family:"Geist Mono",ui-monospace,Menlo,monospace}
#fx{position:fixed;inset:0;width:100vw;height:100vh;z-index:0;display:block;background:radial-gradient(120% 90% at 20% 0%,#132341 0%,#070b14 60%)}
main,nav,footer{position:relative;z-index:1}
nav{position:fixed;top:0;left:0;right:0;z-index:5;display:flex;align-items:center;justify-content:space-between;padding:18px max(4vw,18px);backdrop-filter:blur(14px);-webkit-backdrop-filter:blur(14px);background:linear-gradient(rgba(7,11,20,.7),rgba(7,11,20,0))}
.brand{display:flex;align-items:center;gap:10px;font-weight:400;font-size:16px;letter-spacing:-.03em}
.nl{display:flex;align-items:center;gap:28px;font-size:13.5px;color:var(--sub)}
.nl a:hover{color:var(--ink)}
.pill{display:inline-flex;align-items:center;gap:9px;height:42px;padding:0 20px;border-radius:999px;font-weight:400;font-size:14.5px;letter-spacing:-.01em;border:1px solid var(--line);transition:transform .15s ease,background .2s ease,border-color .2s ease;cursor:pointer;color:var(--ink);background:rgba(255,255,255,.04)}
.pill:hover{border-color:rgba(160,190,255,.35);background:rgba(255,255,255,.08)}
.pill:active{transform:scale(.96)}
.pill.solid{background:var(--ink);color:#08101c;border-color:var(--ink)}
.pill.solid:hover{background:#fff}
.hero{min-height:100svh;display:flex;flex-direction:column;justify-content:center;padding:110px max(6vw,20px) 72px;max-width:1200px;margin:0 auto}
.chip{display:inline-flex;align-items:center;gap:8px;width:max-content;font-size:12px;color:var(--sub);border:1px solid var(--line);border-radius:999px;padding:5px 11px;background:rgba(10,18,34,.4);margin-bottom:28px}
.chip i{width:6px;height:6px;border-radius:50%;background:var(--cool);box-shadow:0 0 10px var(--cool);animation:blink 2.4s ease-in-out infinite}
@keyframes blink{50%{opacity:.35}}
h1{font-size:clamp(46px,8.2vw,116px);line-height:.96;letter-spacing:-.065em;font-weight:300;max-width:12ch}
h1 .g{color:rgba(230,236,247,.42)}
.lede{font-size:clamp(16px,1.4vw,18px);color:var(--sub);max-width:520px;margin-top:26px;letter-spacing:-.01em}
.ctas{display:flex;gap:10px;flex-wrap:wrap;margin-top:32px;align-items:center}
.small{font-size:12.5px;color:rgba(230,236,247,.42);margin-top:14px}
.eq{display:inline-flex;gap:2px;align-items:flex-end;height:14px}
.eq b{width:3px;height:4px;background:currentColor;border-radius:1px;transition:height .08s linear}
section{padding:96px max(6vw,20px);max-width:1200px;margin:0 auto}
.kick{font-size:12px;color:rgba(156,192,255,.8);margin-bottom:16px}
h2{font-size:clamp(32px,4.2vw,56px);line-height:1.02;letter-spacing:-.055em;font-weight:300;max-width:17ch}
h2 em{font-style:normal;color:rgba(230,236,247,.42)}
.p2{color:var(--sub);max-width:520px;margin-top:18px;font-size:16.5px}
.studio{margin-top:48px;border:1px solid var(--line);border-radius:22px;background:rgba(9,16,30,.78);backdrop-filter:blur(18px);-webkit-backdrop-filter:blur(18px);overflow:hidden;box-shadow:0 30px 90px -50px rgba(70,120,255,.3)}
.bar{display:flex;align-items:center;gap:14px;padding:14px 18px;border-bottom:1px solid var(--line);font-size:13px;color:var(--sub)}
.dots{display:flex;gap:7px}.dots i{width:11px;height:11px;border-radius:50%;background:rgba(255,255,255,.12)}
.bar .t{margin-left:auto;display:flex;gap:16px}
.who{display:flex;gap:16px;padding:14px 18px 0;font-size:13px}
.who span{display:inline-flex;align-items:center;gap:7px;color:var(--sub)}
.who b{width:9px;height:9px;border-radius:50%}
.lanes{position:relative;padding:14px 18px 22px}
.lane{display:grid;grid-template-columns:92px 1fr;gap:14px;align-items:center;height:54px;border-top:1px solid rgba(160,190,255,.06)}
.lane:first-child{border-top:0}
.ln{font-size:13px;color:var(--sub)}
.tr{position:relative;height:38px;border-radius:8px;background:rgba(255,255,255,.025)}
.clip{position:absolute;top:3px;bottom:3px;border-radius:7px;overflow:hidden;transform-origin:left center;opacity:0;animation:grow 12s cubic-bezier(.2,.8,.2,1) infinite}
.clip svg{width:100%;height:100%;display:block}
.clip.h{background-color:rgba(255,176,103,.07);background-image:radial-gradient(rgba(255,176,103,.55) .9px,transparent 1.2px);background-size:4px 4px;border:1px solid rgba(255,176,103,.38);color:#ffb067}
.clip.a{background-color:rgba(106,163,255,.07);background-image:radial-gradient(rgba(106,163,255,.6) .9px,transparent 1.2px);background-size:4px 4px;border:1px solid rgba(106,163,255,.4);color:#9cc0ff}
@keyframes grow{0%{opacity:0;transform:scaleX(.05)}6%{opacity:1;transform:scaleX(1)}88%{opacity:1;transform:scaleX(1)}96%,100%{opacity:0;transform:scaleX(1)}}
.ph{position:absolute;top:8px;bottom:8px;width:2px;background:var(--ink);box-shadow:0 0 14px rgba(230,236,247,.8);left:110px;animation:play 12s linear infinite}
@keyframes play{from{left:124px}to{left:calc(100% - 20px)}}
.toast{position:absolute;right:18px;bottom:16px;font-size:12.5px;padding:8px 12px;border-radius:10px;background:rgba(106,163,255,.14);border:1px solid rgba(106,163,255,.4);color:#cfe0ff;opacity:0;animation:toast 12s ease infinite}
@keyframes toast{0%,40%{opacity:0;transform:translateY(6px)}46%,84%{opacity:1;transform:none}92%,100%{opacity:0}}
.feat{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:1px;margin-top:48px;border:1px solid var(--line);border-radius:18px;overflow:hidden;background:var(--line)}
.f{padding:28px;background:rgba(8,14,26,.86);backdrop-filter:blur(14px);-webkit-backdrop-filter:blur(14px)}
.f h3{font-size:19px;letter-spacing:-.035em;font-weight:400;margin:18px 0 8px}
.f p{color:var(--sub);font-size:14.5px}
.f .ic{width:44px;height:44px;border-radius:50%;display:grid;place-items:center;color:#cfe0ff;background-image:radial-gradient(rgba(106,163,255,.55) .9px,transparent 1.2px);background-size:4px 4px;border:1px solid rgba(106,163,255,.28)}
.connect{display:grid;grid-template-columns:1fr 1.05fr;gap:48px;align-items:center}
.steps{list-style:none;padding:0;margin-top:28px;display:grid;gap:14px}
.steps li{display:grid;grid-template-columns:34px 1fr;gap:12px;color:var(--sub)}
.steps li span{width:28px;height:28px;border-radius:50%;display:grid;place-items:center;font-size:13px;border:1px solid var(--line);color:var(--ink)}
.steps b{color:var(--ink);font-weight:500}
.code{position:relative;border:1px solid var(--line);border-radius:16px;background:rgba(4,8,16,.88);padding:22px;font-size:12.5px;line-height:1.7;color:#cdd9f2;overflow:auto;white-space:pre}
.code .k{color:#9cc0ff}.code .s{color:#ffcf9e}
.copy{position:absolute;top:12px;right:12px;height:32px;padding:0 12px;font-size:12.5px;border-radius:9px;border:1px solid var(--line);background:rgba(255,255,255,.06);color:var(--ink);cursor:pointer;font-family:inherit}
.end{text-align:center;padding-top:72px;padding-bottom:120px}
.end h2{margin:0 auto;max-width:14ch}
.end .ctas{justify-content:center}
footer{border-top:1px solid var(--line);padding:28px max(6vw,20px) 44px;color:var(--sub);font-size:13px;display:flex;justify-content:space-between;gap:16px;flex-wrap:wrap;max-width:1280px;margin:0 auto;background:rgba(7,11,20,.6)}
footer a{text-decoration:underline;text-underline-offset:3px}
.rv{opacity:0;transform:translateY(28px);transition:opacity .9s cubic-bezier(.2,.8,.2,1),transform .9s cubic-bezier(.2,.8,.2,1)}
.rv.in{opacity:1;transform:none}
@media(max-width:860px){.feat{grid-template-columns:1fr}.connect{grid-template-columns:1fr}.nl .hide{display:none}.lane{grid-template-columns:64px 1fr}.bar .t{display:none}}
@media(prefers-reduced-motion:reduce){*{animation:none!important;transition:none!important}.rv{opacity:1;transform:none}.clip{opacity:1}}
`;

const FRAG = `precision highp float;
uniform vec2 r;uniform float t;uniform vec2 m;uniform float e;uniform float k;uniform float sc;
float h(vec2 p){return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5453);}
float n(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(h(i),h(i+vec2(1.,0.)),f.x),mix(h(i+vec2(0.,1.)),h(i+vec2(1.,1.)),f.x),f.y);}
float fbm(vec2 p){float s=0.,a=.5;for(int i=0;i<5;i++){s+=a*n(p);p=p*2.03+vec2(1.7,9.2);a*=.5;}return s;}
void main(){
vec2 uv=(gl_FragCoord.xy-.5*r)/r.y;
uv.y+=sc*.35;
vec2 q=uv+.18*vec2(fbm(uv*1.3+t*.04),fbm(uv*1.3-t*.05+4.));
float w=fbm(q*1.7+vec2(t*.03,-t*.02));
vec3 col=mix(vec3(.027,.043,.078),vec3(.075,.137,.255),smoothstep(.95,-.5,uv.y+.45*w-.1));
col+=vec3(.16,.08,.32)*smoothstep(.55,.95,w)*.55;
vec2 px=gl_FragCoord.xy;float cs=7.;vec2 ce=(floor(px/cs)+.5)*cs;
float lum=clamp((dot(col,vec3(.3,.5,.2))-.03)*7.,0.,1.);
float rad=cs*.5*sqrt(lum);
float dt=smoothstep(rad+.6,rad-.6,length(px-ce));
col=mix(vec3(.022,.034,.062),col*1.35,dt*.9);
float amp=.07+.16*e+.1*k;
for(int i=0;i<7;i++){
float fi=float(i);
float ph=fi*1.37;
float y=amp*sin(uv.x*(2.2+fi*.42)+t*(.45+fi*.07)+ph)*(.55+.45*sin(t*.3+fi))+.035*sin(uv.x*9.+t*1.3+ph)*(.3+e)+(fi-3.)*.03-.02+.1*(w-.5);
y+=.08*exp(-6.*length(uv-vec2(m.x,m.y)))*sin(uv.x*14.+t*3.);
float d=abs(uv.y-y);
float g=(.0011+.0012*e)/(d+.0016);
vec3 c=mix(vec3(.45,.65,1.),vec3(.7,.6,1.),fi/6.);
if(i==3)c=vec3(1.,.7,.42);
col+=c*g*.15*smoothstep(1.5,.15,abs(uv.x));
}
col+=vec3(.25,.4,1.)*.02/(length(uv-m)+.2);
col+=vec3(1.,.62,.34)*k*.07*smoothstep(1.2,0.,length(uv));
col*=1.-.42*dot(uv*.85,uv*.85);
col+=(h(gl_FragCoord.xy+fract(t)*91.)-.5)*.035;
gl_FragColor=vec4(pow(col,vec3(.95)),1.);
}`;

const JS = `{
const cv=document.getElementById('fx');
const gl=cv.getContext('webgl',{antialias:false,premultipliedAlpha:false,powerPreference:'high-performance'});
const st={e:0,k:0,mx:0,my:0,tx:0,ty:0,sc:0};
let U=null,prog=null;
if(gl){
const sh=(ty,src)=>{const s=gl.createShader(ty);gl.shaderSource(s,src);gl.compileShader(s);return gl.getShaderParameter(s,gl.COMPILE_STATUS)?s:null;};
const vs=sh(gl.VERTEX_SHADER,'attribute vec2 p;void main(){gl_Position=vec4(p,0.,1.);}');
const fs=sh(gl.FRAGMENT_SHADER,document.getElementById('frag').textContent);
if(vs&&fs){prog=gl.createProgram();gl.attachShader(prog,vs);gl.attachShader(prog,fs);gl.linkProgram(prog);gl.useProgram(prog);
const b=gl.createBuffer();gl.bindBuffer(gl.ARRAY_BUFFER,b);gl.bufferData(gl.ARRAY_BUFFER,new Float32Array([-1,-1,3,-1,-1,3]),gl.STATIC_DRAW);
const loc=gl.getAttribLocation(prog,'p');gl.enableVertexAttribArray(loc);gl.vertexAttribPointer(loc,2,gl.FLOAT,false,0,0);
U={};for(const u of ['r','t','m','e','k','sc'])U[u]=gl.getUniformLocation(prog,u);}
}
const rs=()=>{const d=Math.min(devicePixelRatio||1,1.5);cv.width=innerWidth*d;cv.height=innerHeight*d;if(gl)gl.viewport(0,0,cv.width,cv.height);};
addEventListener('resize',rs);rs();
addEventListener('pointermove',ev=>{st.tx=(ev.clientX/innerWidth-.5)*innerWidth/innerHeight;st.ty=-(ev.clientY/innerHeight-.5);});
const still=matchMedia('(prefers-reduced-motion: reduce)').matches;
let an=null,data=null;
const t0=performance.now();
const loop=()=>{
const t=(performance.now()-t0)/1000;
if(an){an.getByteFrequencyData(data);let s=0;for(let i=2;i<24;i++)s+=data[i];st.e+=(s/(22*255)-st.e)*.25;}else st.e*=.96;
st.k*=.9;st.mx+=(st.tx-st.mx)*.06;st.my+=(st.ty-st.my)*.06;st.sc+=((scrollY/innerHeight)-st.sc)*.1;
if(U){gl.uniform2f(U.r,cv.width,cv.height);gl.uniform1f(U.t,still?3:t);gl.uniform2f(U.m,st.mx,st.my);gl.uniform1f(U.e,st.e);gl.uniform1f(U.k,st.k);gl.uniform1f(U.sc,Math.min(st.sc,3));gl.drawArrays(gl.TRIANGLES,0,3);}
const bars=document.querySelectorAll('.eq b');bars.forEach((x,i)=>{x.style.height=(4+Math.min(10,(data&&an?data[3+i*5]/255:0)*12))+'px';});
if(!still||an)requestAnimationFrame(loop);
};
requestAnimationFrame(loop);
let ac=null,master=null,timer=null,step=0,next=0;
const BPM=92,SPB=60/BPM/4;
const chords=[[57,60,64,67],[53,57,60,64],[48,52,55,59],[55,59,62,65]];
const bass=[45,45,0,45,41,0,41,43,36,0,36,40,43,0,43,47];
const f=n=>440*Math.pow(2,(n-69)/12);
const kick=tm=>{const o=ac.createOscillator(),g=ac.createGain();o.frequency.setValueAtTime(150,tm);o.frequency.exponentialRampToValueAtTime(42,tm+.12);g.gain.setValueAtTime(1,tm);g.gain.exponentialRampToValueAtTime(.001,tm+.42);o.connect(g).connect(master);o.start(tm);o.stop(tm+.45);const d=(tm-ac.currentTime)*1000;setTimeout(()=>{st.k=1;},Math.max(0,d));};
let nb=null;const noise=()=>{if(nb)return nb;nb=ac.createBuffer(1,ac.sampleRate*.3,ac.sampleRate);const c=nb.getChannelData(0);for(let i=0;i<c.length;i++)c[i]=Math.random()*2-1;return nb;};
const hat=(tm,v)=>{const s=ac.createBufferSource();s.buffer=noise();const hp=ac.createBiquadFilter();hp.type='highpass';hp.frequency.value=7500;const g=ac.createGain();g.gain.setValueAtTime(v,tm);g.gain.exponentialRampToValueAtTime(.001,tm+.06);s.connect(hp).connect(g).connect(master);s.start(tm);s.stop(tm+.07);};
const snare=tm=>{const s=ac.createBufferSource();s.buffer=noise();const bp=ac.createBiquadFilter();bp.type='bandpass';bp.frequency.value=1800;const g=ac.createGain();g.gain.setValueAtTime(.5,tm);g.gain.exponentialRampToValueAtTime(.001,tm+.2);s.connect(bp).connect(g).connect(master);s.start(tm);s.stop(tm+.22);};
const bs=(tm,n)=>{const o=ac.createOscillator(),lp=ac.createBiquadFilter(),g=ac.createGain();o.type='sawtooth';o.frequency.value=f(n);lp.type='lowpass';lp.frequency.setValueAtTime(900,tm);lp.frequency.exponentialRampToValueAtTime(180,tm+.22);g.gain.setValueAtTime(.32,tm);g.gain.exponentialRampToValueAtTime(.001,tm+.3);o.connect(lp).connect(g).connect(master);o.start(tm);o.stop(tm+.32);};
const pad=(tm,ns)=>{ns.forEach(n=>{const o=ac.createOscillator(),g=ac.createGain();o.type='triangle';o.frequency.value=f(n+12);o.detune.value=(Math.random()-.5)*14;g.gain.setValueAtTime(0,tm);g.gain.linearRampToValueAtTime(.05,tm+.4);g.gain.linearRampToValueAtTime(0,tm+SPB*16);o.connect(g).connect(master);o.start(tm);o.stop(tm+SPB*16+.05);});};
const sched=()=>{while(next<ac.currentTime+.12){const s=step%16,bar=Math.floor(step/16)%4;if(s%4===0)kick(next);if(s===10)kick(next);if(s===4||s===12)snare(next);hat(next,s%2?.08:.16);if(bass[s])bs(next,bass[s]-12+(bar===2?-5:bar===3?-2:0));if(s===0)pad(next,chords[bar]);next+=SPB;step++;}};
const btn=document.getElementById('hear');const lab=document.getElementById('hearl');
btn.addEventListener('click',()=>{
if(!ac){const C=window.AudioContext||window.webkitAudioContext;if(!C)return;ac=new C();master=ac.createGain();master.gain.value=.55;an=ac.createAnalyser();an.fftSize=256;data=new Uint8Array(an.frequencyBinCount);master.connect(an);an.connect(ac.destination);}
if(timer){clearInterval(timer);timer=null;master.gain.setTargetAtTime(0,ac.currentTime,.05);lab.textContent='Hear it';btn.setAttribute('aria-pressed','false');return;}
ac.resume();master.gain.setTargetAtTime(.55,ac.currentTime,.02);step=0;next=ac.currentTime+.06;timer=setInterval(sched,25);lab.textContent='Stop';btn.setAttribute('aria-pressed','true');if(still)requestAnimationFrame(loop);
});
const io=new IntersectionObserver(es=>es.forEach(x=>{if(x.isIntersecting){x.target.classList.add('in');io.unobserve(x.target);}}),{threshold:.15});
document.querySelectorAll('.rv').forEach(x=>io.observe(x));
const cp=document.getElementById('copy');cp&&cp.addEventListener('click',async()=>{try{await navigator.clipboard.writeText(document.getElementById('cfg').textContent);cp.textContent='Copied';}catch(_){cp.textContent='Select and copy';}setTimeout(()=>cp.textContent='Copy',1600);});
}`;

const WAVE = (seed, n) => {
  let d = "M0 20";
  for (let i = 0; i <= n; i++) {
    const v = Math.abs(Math.sin(i * 0.9 + seed) * Math.sin(i * 0.23 + seed * 2)) * 15 + 2;
    d += ` M${(i / n) * 100} ${20 - v} L${(i / n) * 100} ${20 + v}`;
  }
  return `<svg viewBox="0 0 100 40" preserveAspectRatio="none"><path d="${d}" stroke="currentColor" stroke-width=".7" opacity=".75"/></svg>`;
};

const clip = (who, left, width, delay, seed) =>
  `<div class="clip ${who}" style="left:${left}%;width:${width}%;animation-delay:${delay}s">${WAVE(seed, 40)}</div>`;

const LANES = [
  ["Drums", clip("h", 0, 48, 0, 1) + clip("a", 50, 46, 1.2, 2)],
  ["Bass", clip("a", 8, 40, 2.1, 3) + clip("a", 52, 40, 2.6, 4)],
  ["Keys", clip("h", 4, 30, 3.2, 5) + clip("a", 38, 58, 4.0, 6)],
  ["Vocal", clip("h", 20, 64, 4.8, 7)],
];

const page = (title, body) => `<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<title>${title}</title>
<meta name="description" content="wav0 Studio is a native, open-source music studio for your Mac that your agents can work in.">
<meta name="theme-color" content="#070b14">
<meta property="og:title" content="wav0 Studio">
<meta property="og:description" content="Make the track. Your agents play along.">
<link rel="icon" href="data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" rx="14" fill="#0b1424"/><g color="#e6ecf7">${MARK(64).replace(/<\/?svg[^>]*>/g, "")}</g></svg>`)}">
<link rel="preconnect" href="https://fonts.googleapis.com"><link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link href="https://fonts.googleapis.com/css2?family=Geist:wght@300;400;500&family=Geist+Mono:wght@400&display=swap" rel="stylesheet">
<style>${CSS}</style></head><body>
<canvas id="fx" aria-hidden="true"></canvas>
<nav><a class="brand" href="/">${MARK(24)}wav0</a><div class="nl"><a class="hide" href="/#session">Studio</a><a class="hide" href="/#agents">Agents</a><a class="hide" href="${SOURCE_URL}" rel="noopener">Source</a><a class="pill solid" href="/download" style="height:38px;padding:0 16px;font-size:14px">Download</a></div></nav>
${body}
<footer><span>wav0 Studio is a modified version of <a href="https://github.com/devicedaw/device" rel="noopener">Device</a>, licensed under the GNU AGPL v3 or later. <a href="${SOURCE_URL}" rel="noopener">Source code</a>.</span><span>© op0</span></footer>
<script id="frag" type="x-shader/x-fragment">${FRAG}</script>
<script>${JS}</script>
</body></html>`;

const APPLE = `<svg width="15" height="18" viewBox="0 0 15 18" aria-hidden="true"><path fill="currentColor" d="M12.4 9.6c0-2.3 1.9-3.4 2-3.5-1.1-1.6-2.8-1.8-3.4-1.8-1.4-.1-2.8.9-3.5.9-.7 0-1.8-.9-3-.8C3 4.4 1.6 5.3.8 6.7c-1.7 2.9-.4 7.1 1.2 9.4.8 1.1 1.7 2.4 2.9 2.3 1.2 0 1.6-.7 3-.7s1.8.7 3 .7c1.3 0 2.1-1.1 2.8-2.3.9-1.3 1.3-2.6 1.3-2.6s-2.6-1-2.6-3.9zM10.2 2.9c.6-.8 1.1-1.8 1-2.9-.9 0-2 .6-2.7 1.4-.6.7-1.1 1.8-1 2.8 1 .1 2-.5 2.7-1.3z"/></svg>`;

const CFG = `{\n  <span class="k">"mcpServers"</span>: {\n    <span class="k">"wav0-studio"</span>: {\n      <span class="k">"command"</span>: <span class="s">"/Applications/wav0 Studio.app/Contents/MacOS/wav0-studio"</span>,\n      <span class="k">"args"</span>: [<span class="s">"mcp"</span>, <span class="s">"--client"</span>, <span class="s">"hyperjam"</span>]\n    }\n  }\n}`;

const ICONS = {
  bolt: `<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M13 2 4 14h7l-1 8 9-12h-7z"/></svg>`,
  undo: `<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M9 14 4 9l5-5"/><path d="M4 9h10a6 6 0 0 1 0 12h-3"/></svg>`,
  lock: `<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="11" width="16" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/></svg>`,
};

const home = page("wav0 Studio", `<main>
<header class="hero">
<span class="chip mono"><i></i>wav0 Studio · for macOS · open source</span>
<h1>Make the track. <span class="g">Your agents play along.</span></h1>
<p class="lede">A fast, native music studio for your Mac. Record, arrange and mix with built-in instruments and effects or your own AU, VST3 and CLAP plugins, while your agents work in the same session.</p>
<div class="ctas"><a class="pill solid" href="/download">${APPLE}Download for macOS</a><button class="pill" id="hear" aria-pressed="false"><span class="eq" aria-hidden="true"><b></b><b></b><b></b><b></b></span><span id="hearl">Hear it</span></button></div>
<p class="small">Free and open source. No subscription.</p>
</header>
<section id="session">
<p class="kick mono rv">One session</p>
<h2 class="rv">You play. <em>Your agents fill in the rest.</em></h2>
<p class="p2 rv">Ask for a bassline, a drum fill or a mix pass. Agents read the project, add tracks and devices, write parts and drive the transport while you keep playing.</p>
<div class="studio rv"><div class="bar"><span class="dots"><i></i><i></i><i></i></span><span class="mono">late-night-demo.wav0</span><span class="t mono"><span>92 BPM</span><span>4/4</span><span>A minor</span></span></div>
<div class="who"><span><b style="background:var(--warm)"></b>You</span><span><b style="background:var(--cool)"></b>hyperjam</span></div>
<div class="lanes">${LANES.map(([n, c]) => `<div class="lane"><span class="ln">${n}</span><div class="tr">${c}</div></div>`).join("")}<div class="ph"></div><div class="toast mono">hyperjam added a bassline · ⌘Z undoes it</div></div></div>
</section>
<section>
<p class="kick mono rv">Built for it</p>
<h2 class="rv">Native speed. <em>Agent-safe by design.</em></h2>
<div class="feat">
<div class="f rv"><span class="ic">${ICONS.bolt}</span><h3>Fast where it counts</h3><p>A real-time C++ engine that never blocks the audio thread, and a GPU-drawn timeline, piano roll and meters.</p></div>
<div class="f rv"><span class="ic">${ICONS.undo}</span><h3>One undo per agent edit</h3><p>Every change an agent asks for is checked first and lands as a single undo step. Nothing half-applied.</p></div>
<div class="f rv"><span class="ic">${ICONS.lock}</span><h3>Local by default</h3><p>Agents reach your session over a loopback-only link with a per-install key. No cloud sits between them and your project.</p></div>
</div>
</section>
<section id="agents" class="connect">
<div><p class="kick mono rv">Connect</p><h2 class="rv">Bring your hyperjam <em>into the room.</em></h2>
<ol class="steps rv"><li><span>1</span><div>Open <b>Settings › General</b> in wav0 Studio.</div></li><li><span>2</span><div>Press <b>Connect hyperjam</b>. It turns on the local link and copies the setup.</div></li><li><span>3</span><div>Your hyperjam joins the session. Claude Desktop, Cursor and other MCP apps work the same way.</div></li></ol></div>
<div class="code mono rv"><button class="copy" id="copy">Copy</button><span id="cfg">${CFG}</span></div>
</section>
<section class="end"><h2 class="rv">Your studio. <em>Your agents in it.</em></h2><div class="ctas rv"><a class="pill solid" href="/download">${APPLE}Download for macOS</a><a class="pill" href="${SOURCE_URL}" rel="noopener">View source</a></div></section>
</main>`);

const download = page("Download wav0 Studio", `<main><header class="hero"><span class="chip mono"><i></i>macOS 13 or later · Apple silicon and Intel</span><h1>Almost <span class="g">ready.</span></h1><p class="lede">The signed macOS build of wav0 Studio is being packaged right now. Check back shortly, or build it yourself from the source.</p><div class="ctas"><a class="pill solid" href="${SOURCE_URL}" rel="noopener">View source</a><a class="pill" href="/">Back</a><button class="pill" id="hear" aria-pressed="false"><span class="eq" aria-hidden="true"><b></b><b></b><b></b><b></b></span><span id="hearl">Hear it</span></button></div></header></main>`);

const notFound = page("wav0", `<main><header class="hero"><h1>Not <span class="g">here.</span></h1><div class="ctas"><a class="pill solid" href="/">Home</a><button class="pill" id="hear" aria-pressed="false"><span class="eq" aria-hidden="true"><b></b><b></b><b></b><b></b></span><span id="hearl">Hear it</span></button></div></header></main>`);

export default {
  async fetch(req) {
    const { pathname } = new URL(req.url);
    const html = (b, s = 200) => new Response(b, { status: s, headers: { "content-type": "text/html; charset=utf-8", "cache-control": "public, max-age=300", "x-content-type-options": "nosniff", "referrer-policy": "strict-origin-when-cross-origin" } });
    if (pathname === "/download" || pathname === "/download/") return DOWNLOAD_URL ? Response.redirect(DOWNLOAD_URL, 302) : html(download);
    if (pathname === "/source") return Response.redirect(SOURCE_URL, 302);
    if (pathname === "/discord") return Response.redirect("https://discord.gg/txUhHEXHs9", 302);
    if (pathname === "/") return html(home);
    return html(notFound, 404);
  },
};
