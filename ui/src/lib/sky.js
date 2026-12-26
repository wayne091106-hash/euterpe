// Weather over the page. Every particle is moved and drawn by the graphics chip from the time alone, so the processor only says what time it is.
import { unseen } from './sight.svelte.js'
export const KINDS = ['snow', 'rain', 'petal', 'leaf', 'fly', 'dust']
const WORDS = [[/雪|snow|winter|xmas|christmas|冬/i, 'snow'], [/雨|rain|淋|傘|伞/i, 'rain'], [/櫻|樱|桜|sakura|花|blossom|春/i, 'petal'], [/秋|葉|叶|楓|枫|autumn|leaf|leaves/i, 'leaf'], [/螢|萤|蛍|firefl|夏/i, 'fly'], [/星|夜|宇宙|月|star|night|moon|galaxy/i, 'dust']]
/** What fits: the name of the song first, then the time of the year. */
export const weather = (name = '', month = new Date().getMonth()) => WORDS.find(w => w[0].test(name))?.[1] ?? ['snow', 'snow', 'petal', 'petal', 'rain', 'rain', 'fly', 'fly', 'leaf', 'leaf', 'leaf', 'snow'][month]
const COUNT = { snow: 110, rain: 120, petal: 46, leaf: 34, fly: 30, dust: 80 }
const VS = `attribute vec4 a;attribute float n;uniform vec2 R,M;uniform vec4 P,U;uniform float Q;uniform float T,W,D,B,K,N,dark;varying vec4 c;varying vec4 q;
float G(float x){float t=clamp((x-P.x)/max(P.z,1.),0.,1.);return P.y-4.*Q*t*(1.-t);}
float h(float x){return fract(sin(x*127.1)*43758.5453);}
void main(){vec2 p;float s=4.,al=1.,sp=0.,z=a.w;q=vec4(0.);
 if(K<.5){float v=13.+z*z*46.;s=(z>.93?17.:3.+z*5.)+a.z;float w=R.x+80.;p=vec2(mod(a.x*w+W*(.25+z)+sin(T*(.35+a.z*.5)+a.y*6.3)*(9.+z*16.),w)-40.,mod(a.y*(B+60.)+T*v,B+60.)-30.);al=z>.93?.3:.4+z*.5;sp=z;}
 else if(K<1.5){if(n<N*.26){float t=T*(1.+a.z*.8)+a.x*9.,k=floor(t),f=fract(t);s=26.;p=vec2(P.x+14.+h(k+a.y*77.)*(P.z-28.),0.);p.y=G(p.x);al=(1.-f)*.75;sp=f;q.x=1.;}else{float v=520.+z*620.,w=R.x+160.;s=26.+z*34.;float y=mod(a.y*(B+90.)+T*v,B+90.)-45.;p=vec2(mod(a.x*w+W*.6-y*.09,w)-80.,y);al=.16+z*.34;}}
 else if(K<3.5){float rest=step(n,11.5)*step(1.,P.z);if(rest>.5){p=vec2(P.x+30.+a.x*(P.z-60.),0.);p.y=G(p.x)-1.5;s=16.+a.z*8.;al=smoothstep(0.,2.,T-4.-n*7.);q=vec4(1.,a.y*6.3,.42,a.z);}
  else{float v=24.+z*34.,w=R.x+120.,y=mod(a.y*(B+80.)+T*v,B+80.)-40.,t=T*(.5+a.z*.6)+a.x*6.3;p=vec2(mod(a.x*w+W*(.5+z)+T*(7.+z*9.)+sin(t)*34.,w)-60.,y+cos(t*2.)*5.);s=(K<2.5?13.:18.)+z*12.;al=.55+z*.4;q=vec4(0.,t*1.3+a.y*6.3,.25+.75*abs(cos(t*1.1+a.y*3.)),a.z);}}
 else if(K<4.5){float t=T*(.1+a.z*.12)+a.w*40.;p=vec2(a.x*R.x+sin(t*2.1+a.y*6.)*70.+sin(t*.7)*110.,B*(.18+a.y*.78)+cos(t*1.7+a.x*5.)*46.);s=30.+z*30.;al=pow(max(0.,sin(T*(.7+a.z*.7)+a.x*20.)),1.6);}
 else{float w=R.x+20.;p=vec2(mod(a.x*w+T*(1.5+z*4.)+W*z*.4,w)-10.,mod(a.y*(B+20.)-T*(1.+z*3.),B+20.)-10.);s=z>.86?20.:3.+z*4.;al=.25+.75*pow(.5+.5*sin(T*(.6+a.z*1.6)+a.x*40.),3.);sp=z;}
 vec2 d=p-M;float g=length(d);if(q.x<.5&&K!=1.)p+=d/max(g,1.)*exp(-g*g/7000.)*46.;
 if(q.x<.5){float b=P.z>1.?G(p.x)+6.:B;al*=1.-smoothstep(b-34.,b-4.,p.y);}
 if(p.x>U.x-s&&p.x<U.z+s&&p.y>U.y-s&&p.y<U.w+s)al=0.;
 c=vec4(a.xyz,al);q.z=q.z;if(K<1.5||K>3.5)q.w=sp;gl_Position=vec4(p.x/R.x*2.-1.,1.-p.y/R.y*2.,0.,1.);gl_PointSize=al<=.003?0.:s*D;}`
const FS = `precision mediump float;varying vec4 c;varying vec4 q;uniform highp float K,dark;uniform vec3 hot;
void main(){vec2 p=gl_PointCoord*2.-1.;float r=length(p),e=0.;vec3 k=vec3(1.);
 if(K<.5){if(r>1.)discard;float b=q.w>.93?.55:.72;e=1.-smoothstep(b*.45,1.,r);k=mix(mix(vec3(.60,.71,.83),vec3(.74,.82,.90),q.w),vec3(.93,.96,1.),dark);}
 else if(K<1.5){if(q.x>.5){vec2 z=vec2(p.x,(p.y)*3.2);float o=length(z),f=q.w;e=(1.-smoothstep(.05,.16,abs(o-f*.9)))*step(p.y,.06);}else{float x=abs(p.x+p.y*.09);e=(1.-smoothstep(.018,.075,x))*smoothstep(-1.,.7,p.y)*(1.-smoothstep(.86,1.,p.y));}k=mix(vec3(.36,.50,.64),vec3(.78,.88,1.),dark);}
 else if(K<3.5){float s=sin(q.y),o=cos(q.y);if(q.x>.5)p.y/=q.z;p=mat2(o,-s,s,o)*p;if(q.x<.5)p.x/=q.z;
  if(K<2.5){float y=p.y*.5+.5,w=.70*sqrt(max(0.,1.-p.y*p.y*1.12))*(.52+.62*y),n=max(0.,.20-abs(p.x))*1.5;e=1.-smoothstep(w-.10,w,abs(p.x));e*=1.-smoothstep(.90-n-.07,.90-n,p.y);k=mix(vec3(.93,.52,.64),vec3(1.,.86,.90),smoothstep(-.7,.7,p.y+c.x*.3));k*=.94+.06*cos(p.x*9.);}
  else{float w=.50*pow(max(0.,1.-p.y*p.y),.8)*(1.-.28*p.y);w*=1.+.10*sin(p.y*17.);e=1.-smoothstep(w-.08,w,abs(p.x));float v=1.-smoothstep(.0,.045,abs(p.x));float u=1.-smoothstep(.0,.05,abs(fract(p.y*3.-abs(p.x)*2.2)-.5));k=mix(mix(vec3(.80,.27,.13),vec3(.93,.60,.16),c.x),vec3(.60,.38,.14),c.z*.4);k=mix(k,k*1.28,max(v,u*.35));e=max(e,(1.-smoothstep(.02,.05,abs(p.x)))*step(-1.,p.y)*step(p.y,-.8)*.8);}}
 else if(K<4.5){if(r>1.)discard;float g=exp(-r*r*7.)*.55+exp(-r*r*90.);e=g*(1.-smoothstep(.8,1.,r));k=mix(vec3(.95,.70,.12),vec3(1.,.93,.52),max(dark,exp(-r*r*60.)));}
 else{if(q.w>.86){vec2 z=abs(p);e=exp(-z.x*26.)*exp(-z.y*3.4)+exp(-z.y*26.)*exp(-z.x*3.4)+exp(-r*r*30.)*.8;e*=1.-smoothstep(.7,1.,r);}else e=1.-smoothstep(.2,1.,r);k=mix(hot,vec3(1.),dark*.75);}
 float o=clamp(e,0.,1.)*c.a;if(o<.004)discard;gl_FragColor=vec4(k*o,o);}`
export function sky(cv, { kind, dark, calm, avoid, busy }) {
  const g = cv.getContext('webgl', { alpha: true, antialias: false, depth: false, stencil: false, powerPreference: 'low-power', premultipliedAlpha: true }); if (!g) return { destroy() {} }
  const sh = (t, s) => { const o = g.createShader(t); g.shaderSource(o, s); g.compileShader(o); return o }, pr = g.createProgram(); g.attachShader(pr, sh(g.VERTEX_SHADER, 'precision highp float;' + VS)); g.attachShader(pr, sh(g.FRAGMENT_SHADER, FS)); g.linkProgram(pr); if (!g.getProgramParameter(pr, g.LINK_STATUS)) { console.error(g.getProgramInfoLog(pr) || g.getShaderInfoLog(g.getAttachedShaders(pr)[0])); return { destroy() {} } } g.useProgram(pr)
  const k = KINDS.indexOf(kind), L = {}, u = n => L[n] ??= g.getUniformLocation(pr, n); let arc = 0, N = 0, W = 0, H = 0, D = 1, raf = 0, last = 0, T = 40 + Math.random() * 400, wind = 0, blow = 0, mx = -999, my = -999, sx = -999, sy = -999, dead = false, tick = 0, rate = 1, moved = performance.now(), pill = [0, 0, 0, 0], shut = [-9, -9, -9, -9], drift = null; const t0 = T
  g.enable(g.BLEND); g.blendFunc(g.ONE, g.ONE_MINUS_SRC_ALPHA)
  const over = () => document.querySelector('.over:not(.wait)')
  function look() { const o = over(), f = (o ?? document).querySelector(o ? '.lg[data-ledge]' : '[data-band] [data-ledge]'), r = f?.getBoundingClientRect(); pill = r?.height ? [r.left, r.top, r.width, 1] : [0, H, 0, 0]; const Q = +f?.dataset.arc || 0; arc = Q; g.uniform1f(u('Q'), Q); const v = avoid?.(); shut = v?.width ? [v.left, v.top, v.right, v.bottom] : [-99, -99, -99, -99]; const b = r?.height ? r.top + 6 : H; g.uniform4f(u('P'), ...pill); g.uniform4f(u('U'), ...shut); g.uniform1f(u('B'), b); g.uniform1f(u('dark'), dark() || o ? 1 : 0); const m = /([\d.]+)\D+([\d.]+)\D+([\d.]+)/.exec(hot()); g.uniform3f(u('hot'), m[1] / 255, m[2] / 255, m[3] / 255); drift?.place(pill, !!o, Q); if (f?.dataset.x) drift?.star(+f.dataset.x) }
  let hx, hs = ''; const hot = () => { const c = getComputedStyle(document.documentElement).getPropertyValue('--hot'); if (c !== hs) { hs = c; const x = new OffscreenCanvas(1, 1).getContext('2d'); x.fillStyle = c; x.fillRect(0, 0, 1, 1); hx = [...x.getImageData(0, 0, 1, 1).data].join(' ') } return hx }
  function fit() { D = Math.min(1.25, devicePixelRatio); W = innerWidth; H = innerHeight; cv.width = Math.round(W * D); cv.height = Math.round(H * D); g.viewport(0, 0, cv.width, cv.height); N = Math.round(COUNT[kind] * Math.min(1.25, Math.max(.4, W / 1500))); const a = new Float32Array(N * 5); let s = 7; const rnd = () => (s = s * 16807 % 2147483647) / 2147483647; for (let i = 0; i < a.length; i++) a[i] = i % 5 === 4 ? (i / 5 | 0) : rnd(); g.bindBuffer(g.ARRAY_BUFFER, fit.b ??= g.createBuffer()); g.bufferData(g.ARRAY_BUFFER, a, g.STATIC_DRAW); for (const [n, c, o] of [['a', 4, 0], ['n', 1, 16]]) { const l = g.getAttribLocation(pr, n); g.enableVertexAttribArray(l); g.vertexAttribPointer(l, c, g.FLOAT, false, 20, o) }
    g.uniform2f(u('R'), W, H); g.uniform1f(u('D'), D); g.uniform1f(u('K'), k); g.uniform1f(u('N'), N); look() }
  // Slow things need no more than sixty pictures a second, and none at all once nobody has been there for a while and no music plays.
  // Between two pictures it sleeps, so a fast screen does not wake it for nothing. What drifts slowly needs fewer pictures than rain or a hand in the snow.
  let nap = 0; function loop(now) { raf = 0; if (dead || unseen()) return; const dt = now - last; last = now; const s = Math.min(.05, dt / 1000), want = busy?.() || now - moved < 40000 ? 1 : 0; rate += (want - rate) * (1 - Math.exp(-s * .8)); if (!want && rate < .01) return
    T += s * rate; wind *= Math.exp(-s * 1.4); blow += wind * s; sx += (mx - sx) * (1 - Math.exp(-s * 7)); sy += (my - sy) * (1 - Math.exp(-s * 7)); if (++tick % 20 === 0) look(); draw(); drift?.step(s, T - t0); nap = setTimeout(() => { nap = 0; raf = requestAnimationFrame(loop) }, k === 1 || now - moved < 900 || drift?.lively ? 13 : 20) }
  function draw() { g.uniform1f(u('T'), T - (k > 1 && k < 4 ? t0 : 0)); g.uniform1f(u('W'), blow); g.uniform2f(u('M'), sx, sy); g.clearColor(0, 0, 0, 0); g.clear(g.COLOR_BUFFER_BIT); g.drawArrays(g.POINTS, 0, N) }
  const wake = () => { if (raf || nap || dead || unseen()) return; last = performance.now(); if (calm()) { look(); draw() } else raf = requestAnimationFrame(loop) }
  const move = e => { const dx = e.clientX - mx; if (mx < -900) { sx = e.clientX; sy = e.clientY } else if (Math.abs(dx) < 90) wind = Math.max(-120, Math.min(120, wind + dx * .55)); mx = e.clientX; my = e.clientY; moved = performance.now(); wake() }
  if (kind === 'snow' && !calm()) import('./drift.js').then(m => { if (!dead) { drift = m.drift(cv.parentElement ?? document.body, { dark, seen: () => { moved = performance.now(); wake() } }); drift.place(pill, !!over(), arc) } })
  addEventListener('resize', fit); addEventListener('pointermove', move, { passive: true }); document.addEventListener('visibilitychange', wake); fit(); wake()
  return { wake, destroy() { dead = true; cancelAnimationFrame(raf); clearTimeout(nap); drift?.destroy(); removeEventListener('resize', fit); removeEventListener('pointermove', move); document.removeEventListener('visibilitychange', wake); g.getExtension('WEBGL_lose_context')?.loseContext() }, get drift() { return drift }, get T() { return T } }
}
