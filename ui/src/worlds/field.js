// 星野, an open-air screen under a long exposure. Every trail is as long as the song has run; the song's own star sets behind the hills when it ends.
import { VS, HD, glass, clamp } from './core.js'
const RINGS = 1024
// Land is baked as amounts, not colours, so another song only changes the light: r sky light, g screen light, b rim light, a cover.
const LAND = HD + `uniform vec4 scr;uniform float hz,k,mode;uniform vec4 car;uniform sampler2D cars;
float cut(float d){return clamp(d*S+.5,0.,1.);}
float ridge(float x,float y,float a,float f,float s){return y-a*(.5+.5*sin(x*f+s))*(.6+.4*sin(x*f*2.7+s*3.))-a*.16*sin(x*f*9.+s);}
void main(){vec2 p=P;float x=p.x/k,cx=(scr.x+scr.z*.5)/k,y=(p.y-hz)/k;
 if(mode>.5){vec2 q=(p-car.xy)/car.zw;if(q.x<0.||q.y<0.||q.x>1.||q.y>1.)discard;vec4 c=texture(cars,q);if(c.a<.004)discard;o=vec4(0.,0.,c.r,c.a);return;}
 vec3 c=vec3(0.);float a=0.,m;x+=640.-cx*.6;
 m=cut((y-ridge(x,-22.,92.,.0052,1.2))*k);c=mix(c,vec3(mix(.17,.42,clamp((y+170.)/170.,0.,1.)),0.,0.),m);a=max(a,m);
 m=cut((y-ridge(x,-8.,44.,.0088,4.1))*k);c=mix(c,vec3(mix(.07,.21,clamp((y+100.)/100.,0.,1.)),0.,0.),m);a=max(a,m);
 float tr=pow(abs(sin(x*.19+sin(x*.043+2.2)*3.)),3.)*(.35+.65*vn(vec2(x*.23,3.)))+.35*vn(vec2(x*.9,9.));
 m=cut((y-ridge(x,1.,9.,.013,2.2)+13.*tr)*k);c=mix(c,vec3(.018,0.,0.),m);a=max(a,m);
 // legs stand in the field, the light of the screen falls on the ground before it
 float l=0.;for(int i=0;i<3;i++){float lx=scr.x+scr.z*(i==0?.10:i==1?.5:.90);l=max(l,step(scr.y+scr.w,p.y)*cut(3.4*k-abs(p.x-lx))*cut(hz+5.*k-p.y));}
 float H=max(1.,hz-scr.y-scr.w),t=(p.y-scr.y-scr.w)/H;if(t>0.&&t<1.){float d=min(abs(p.x-mix(scr.x+scr.z*.10,scr.x+scr.z*.5,t)),abs(p.x-mix(scr.x+scr.z*.90,scr.x+scr.z*.5,t)));l=max(l,cut(1.*k-d));}
 m=cut(y*k);vec2 g=vec2((p.x-scr.x-scr.z*.5)/(scr.z*1.35),y/134.);float r=length(g);vec3 f=vec3(.02,.62*smoothstep(1.,.02,r)*mix(1.,.45,smoothstep(0.,.35,r)),0.);c=mix(c,f,m);a=max(a,m);
 c=mix(c,vec3(.006,0.,0.),l);a=max(a,l);o=vec4(c,a);}`
// Blades are made from their own number alone, far ones first, so there is nothing to upload.
const BLADE = `#version 300 es
precision highp float;precision highp int;uniform vec2 R;uniform vec4 scr;uniform float hz,k,N;out vec4 c;
float r(int i,uint s){uint h=uint(i)*747796405u+s*2891336453u;h^=h>>15;h*=2246822519u;h^=h>>13;h*=3266489917u;h^=h>>16;return float(h)*(1./4294967295.);}
void main(){int i=gl_InstanceID,v=gl_VertexID;float H=R.y-hz,q=pow((float(i)+r(i,1u))/N,1.55),y=hz+3.*k+q*(H+16.*k),d=(y-hz)/(220.*k),x=(r(i,2u)*1.04-.02)*R.x,h=(2.+min(d,1.3)*22.*(.5+r(i,3u)))*k,t=float(v/2)/4.;
 float bend=(r(i,4u)-.5)*9.*(1.+d)*k,side=(r(i,5u)-.5)*4.*k,px=mix(mix(x,x+side,t),mix(x+side,x+bend,t),t),py=mix(mix(y,y-h*.6,t),mix(y-h*.6,y-h,t),t),w=(.35+min(d,1.3)*.5)*k*(1.-.72*t);
 px+=(v%2==0?-w:w);float g=length(vec2((x-scr.x-scr.z*.5)/(scr.z*1.03),d*1.5)),li=exp(-g*g*1.5),j=.5+.6*r(i,6u);
 c=vec4(.03+.05*j*r(i,7u),(.06+.95*li)*j,0.,.36+.34*r(i,8u));gl_Position=vec4(px/R.x*2.-1.,1.-py/R.y*2.,0,1);}`
const BLADEF = `#version 300 es
precision highp float;in vec4 c;out vec4 o;void main(){o=c;}`
const SKY = HD + `uniform sampler2D land,stars;uniform vec2 pole,home;uniform float hz,k,A,th,E,F,Tm,lit;uniform vec4 scr;uniform vec3 C0,C1,C2;uniform vec4 tail;uniform float pick;
const float TAU=6.2831853;
vec3 ring(float i,float sp,float row,float r,float an,float gain){vec4 a=texelFetch(stars,ivec2(int(i),int(row)),0);float rc=(i+.5+(a.x-.5)*.7)*sp,d=(r-rc)*k,w=max(a.w*2.2*k,.0),px=w*S,c=clamp(.5+(max(px,1.)*.5-abs(d)*S),0.,1.)*min(px,1.);
 float t=mod(an-a.y*TAU,TAU),q=t/max(th,1e-4),on=clamp((th-t)*r*k*S+.5,0.,1.)*step(1e-4,th);vec3 col=texelFetch(stars,ivec2(int(i),int(row)+1),0).rgb;col*=col;
 float e=a.z*gain,l=c*on*(.14+.86*q*q)*e;float back=t-th;if(back>3.14)back-=TAU;float h=length(vec2(d,back*r*k));float hot=step(.9,a.w)*exp(-h*h/(1.6*k*k*a.w*a.w))*(.8+.25*sin(Tm*3.+i*7.))*step(1e-4,th+.01);
 return col*l+mix(col,vec3(1.),.5)*hot*e*1.4;}
void main(){vec2 p=P;float v=clamp(p.y/hz,0.,1.);vec3 dark=C0*.42+vec3(.0006,.0011,.0028),mid=C1*.17+vec3(.0008,.0016,.0045),glow=C1*.60+C2*.018+vec3(.002,.003,.006);
 vec3 c=v<.55?mix(dark,mid*.62,v/.55):mix(mid*.62,glow,pow((v-.55)/.45,1.35));vec4 g=texture(land,vec2(gl_FragCoord.xy)/(R*S));
 vec2 q=p-pole;float r=length(q),an=atan(q.y,q.x);
 if(g.a<.996){float u=r/k;float open=.62+.55*E;
  float i=floor(u/1.5);if(i<1022.){c+=ring(i,1.5,0.,u,an,.42*open);}
  float j=floor(u/3.4),j2=fract(u/3.4)<.5?j-1.:j+1.;if(j<511.){c+=ring(j,3.4,2.,u,an,open*(j==pick?3.4:1.));if(j2>=0.)c+=ring(j2,3.4,2.,u,an,open*(j2==pick?3.4:1.));}
  // the song's own star: what is still ahead is dotted, what has been is burnt in
  float a=mod(an-home.y+1.5708,TAU)-1.5708,d=abs(r-home.x),run=tail.x,all=tail.y;
  if(a>run+.03&&a<all){float s=(a-run)*home.x/(8.*k),f=(fract(s)-.5)*8.*k;float dd=length(vec2(d,f));c+=vec3(1.,.86,.62)*.34*clamp((1.05*k-dd)*S+.5,0.,1.);}
  if(run>.0004){float z=clamp(a/run,0.,1.),w=mix(1.3,3.,z)*k;float m=clamp(.5+(w*.5-d)*S,0.,1.)*step(0.,a)*clamp((run-a)*home.x*S+.5,0.,1.);c=mix(c,vec3(1.,.77,.43),m*(.06+.94*pow(z,1.6)));}
 }
 float a=home.y+tail.x;vec2 hp=pole+home.x*vec2(cos(a),sin(a));float hd=length(p-hp)/k*(1.-.22*F);vec3 star=vec3(1.,.83,.56)*(exp(-hd*hd/7.)*2.2+exp(-hd/4.2)*.75+exp(-hd/15.)*.13)*(.85+.3*E)*tail.z;c+=star*(1.-g.a);
 vec3 lamp=mix(C1,C2,.55)*lit;c*=1.-g.a;c+=(glow*g.r+C0*.05)*g.a+lamp*(g.g*g.a*.55+g.b*1.5*g.a);
 // light in the air round the screen
 vec2 sc=scr.xy+scr.zw*.5;float sd=length((p-sc)*vec2(1.,1.15))/scr.z;c+=lamp*.105*exp(-max(sd-.42,0.)*2.9)*mix(1.,.35,g.a);
 c=out3(c);c+=(h1(gl_FragCoord.xy)-.5)/200.;o=vec4(clamp(c,0.,1.)*A,A);}`
/** Where everything stands for a window. Lengths in CSS pixels. */
export function plot(w, h, { tv = false, words = false, long = false, r = 16 / 9 } = {}) {
  if (w < 760 || h > w * 1.15) {
    const k = clamp(w / 400, .9, 1.7), pad = Math.max(16, w * .045), sw = Math.min(w - pad * 2, 620, (h - 440) * 16 / 9 + (tv ? 90 : 0), h * .72) * (r < 1.4 ? .7 : 1), sh = sw / r, c = w / 2 - 34 * Math.min(1.4, k), top = 62, rest = 312 * Math.min(1.15, k) + (long ? 34 : 0), hz = clamp(h - rest - sh, top + 60, top + c), up = Math.min(c, hz - top), R0 = (c * c + up * up) / (2 * up), py = hz - up + R0, a = Math.asin(Math.min(1, c / R0)), a0 = up > c ? -Math.PI : -Math.PI / 2 - a
    return { tall: true, k, w, h, hz, sx: (w - sw) / 2, sy: hz + 12 * k, sw, sh, px: w / 2, py, R0, a0, sweep: a * 2, pad }
  }
  const z = clamp(Math.min(w / 1280, h / 820), .66, 2.2), hz = Math.round(h - Math.max(206, 220 * z)), pad = Math.max(24, 48 * z), legs = 54 * z; let sw = 416 * z * (tv ? 1.35 : 1.08); if (tv) sw = Math.max(sw, 480); sw = Math.min(sw, (hz - legs - 56) * 16 / 9, w * .56); let sh = sw * 9 / 16; if (r < 1.4) sw = sh = Math.min(sh * 1.3, hz - legs - 64); const sx = Math.max(pad, Math.min(180 * z, w * .14)), sy = hz - legs - sh, px = sx + sw / 2, py = sy + sh * .36
  const far = Math.min(596 * z, w - pad - 86 - px), near = Math.max(Math.hypot(sw / 2, Math.max(py - sy, sy + sh - py)) + 26 * z, sw / 2 + 60 * z), R0 = Math.max(words ? near : far, near), a1 = Math.asin(clamp((hz - py) / R0, -1, 1)), a0 = Math.max(a1 - 66 * Math.PI / 180, Math.asin(clamp((60 - py) / R0, -1, 1)))
  return { tall: false, k: z, w, h, hz, sx, sy, sw, sh, px, py, R0, a0, sweep: a1 - a0, pad }
}
const cars = () => { const c = document.createElement('canvas'); c.width = 520; c.height = 176; const g = c.getContext('2d'); g.scale(2, 2); g.lineWidth = 1.1; g.lineCap = 'round'
  const car = (x, y, s) => { g.save(); g.translate(x, y); g.scale(-s, s); g.fillStyle = '#000'; g.beginPath(); g.moveTo(-40, 0); g.lineTo(-41, -13); g.quadraticCurveTo(-39, -18, -27, -20); g.lineTo(-15, -33); g.quadraticCurveTo(-12, -35, 4, -35); g.lineTo(13, -34); g.quadraticCurveTo(18, -33, 25, -21); g.quadraticCurveTo(40, -18, 41, -11); g.lineTo(41, 0); g.fill(); for (const w of [-24, 25]) { g.beginPath(); g.arc(w, 0, 7.5, 0, 7); g.fill() } g.strokeStyle = '#f00'; g.beginPath(); g.moveTo(-27, -20.5); g.lineTo(-15, -33.5); g.quadraticCurveTo(-12, -35.5, 4, -35.5); g.lineTo(13, -34.5); g.quadraticCurveTo(18, -33.5, 25, -21.5); g.quadraticCurveTo(38, -19, 40.5, -12); g.stroke(); g.restore() }
  car(62, 78, 1.12); car(190, 70, .94); g.fillStyle = '#000'; g.beginPath(); g.arc(55, 27, 5.6, 0, 7); g.fill(); g.beginPath(); g.moveTo(47, 42); g.quadraticCurveTo(48, 32, 56, 32); g.quadraticCurveTo(63, 33, 64, 42); g.fill(); g.strokeStyle = '#f00'; g.beginPath(); g.arc(55, 27, 5.6, 2.4, 4.6); g.stroke(); return c }
// Stars take the colours of covers this player has already seen; a new player starts with plain starlight.
// Every song that was listened to is one of the larger stars: its hour is its place on the circle, and it shines more the more it was played.
function sky(mine) {
  const d = new Uint8Array(RINGS * 4 * 4); let q = 7; const R = () => { q = Math.imul(q ^ q >>> 15, 2246822519) + 0x9e3779b9 | 0; return ((q ^ q >>> 13) >>> 0) / 4294967296 }
  let seen = []; try { seen = Object.values(JSON.parse(localStorage.pig || '{}')).flat().filter(c => Math.hypot(c[1], c[2]) > .05).slice(-900) } catch {}
  const tint = own => { let c = [.86, (R() - .45) * .05, (R() - .5) * .09]; if (own || seen.length > 40) { const s = own ?? seen[R() * seen.length | 0], h = Math.hypot(s[1], s[2]), k = Math.min(.12, h) / h; c = [.84, s[1] * k, s[2] * k] } const l = (c[0] + .3963377774 * c[1] + .2158037573 * c[2]) ** 3, m = (c[0] - .1055613458 * c[1] - .0638541728 * c[2]) ** 3, s = (c[0] - .0894841775 * c[1] - 1.291485548 * c[2]) ** 3; return [4.0767416621 * l - 3.3077115913 * m + .2309699292 * s, -1.2684380046 * l + 2.6097574011 * m - .3413193965 * s, -.0041960863 * l - .7034186147 * m + 1.707614701 * s].map(v => Math.sqrt(clamp(v)) * 255) }
  for (let i = 0; i < RINGS; i++) for (const big of [0, 1]) { const at = (big * 2 * RINGS + i) * 4, c = (big * 2 * RINGS + RINGS + i) * 4; d[at] = R() * 255; d[at + 1] = R() * 255; d[at + 2] = 255 * (big ? .30 + .70 * R() ** 1.7 : .16 + .5 * R() ** 2); d[at + 3] = 255 * (big ? .26 + .68 * R() ** 4 : .22); if (big && R() < .1) d[at + 2] = 0; d.set(tint(), c); d[c + 3] = 255 }
  for (const m of mine) { const at = (2 * RINGS + m.j) * 4, c = (3 * RINGS + m.j) * 4, n = Math.min(1, Math.log2(1 + m.n) / 4.5); d[at] = 128; d[at + 1] = m.a; d[at + 2] = 255 * (.58 + .42 * n); d[at + 3] = 255 * (.42 + .56 * n); if (m.c) d.set(tint(m.c), c) }
  return d
}
const TAU = Math.PI * 2, spin = (L, x) => Math.max(.0002, L.sweep * x * (L.tall ? .6 : 1))
/** Gives each song a ring. The newest come first and are spread over the whole sky; `far` is the last ring in sight. */
export function place(songs, far) {
  const from = 34, room = Math.max(1, Math.min(510, Math.floor(far)) - from), l = songs.slice(0, room), step = 0.6180339887; const taken = new Set()
  return l.map((x, i) => { let j = Math.floor((i * step % 1) * room); while (taken.has(j)) j = (j + 1) % room; taken.add(j); return { ...x, j: from + j } })
}
export function field(cv, wake) {
  let land, blade, main, T = {}, plan = null, cfg = null, mine = []
  const g = glass(cv, g => {
    main = g.program(VS, SKY, ['R', 'S', 'land', 'stars', 'pole', 'home', 'hz', 'k', 'A', 'th', 'E', 'F', 'Tm', 'lit', 'scr', 'C0', 'C1', 'C2', 'tail', 'pick']); land = g.program(VS, LAND, ['R', 'S', 'scr', 'hz', 'k', 'mode', 'car', 'cars']); blade = g.program(BLADE, BLADEF, ['R', 'scr', 'hz', 'k', 'N'])
    T.land = g.texture(0); T.stars = g.texture(1, { near: true }); T.cars = g.texture(2, { mip: true }); T.stars.data(RINGS, 4, sky(mine)); T.cars.put(cars())
    return g => { const { gl } = g; gl.useProgram(main.p); gl.uniform1i(main.u.land, 0); gl.uniform1i(main.u.stars, 1); gl.useProgram(land.p); gl.uniform1i(land.u.cars, 2) }
  }, wake); if (!g) return null; const { gl } = g
  function bake(L) {
    g.bake(T.land, cv.width, cv.height, () => {
      const u = land.u; g.frame(land); gl.uniform4f(u.scr, L.sx, L.sy, L.sw, L.sh); gl.uniform1f(u.hz, L.hz); gl.uniform1f(u.k, L.k); gl.uniform1f(u.mode, 0); const z = L.k * (L.tall ? .8 : 1), x = L.tall ? -2e4 : L.sx + L.sw + 40 * L.k, y = L.tall ? L.sy + L.sh + 2 * L.k : L.hz - 30 * L.k; gl.uniform4f(u.car, x, y, 260 * z, 88 * z); g.draw()
      const N = Math.min(11000, Math.round(5200 * (L.w / L.k / 1280) * Math.max(1, (L.h - L.hz) / L.k / 220))), split = Math.round(N * clamp((y + 78 * z - L.hz) / (L.h - L.hz + 16 * L.k)) ** (1 / 1.55)); gl.enable(gl.BLEND); gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE)
      const grass = () => { gl.useProgram(blade.p); gl.uniform2f(blade.u.R, g.w, g.h); gl.uniform4f(blade.u.scr, L.sx, L.sy, L.sw, L.sh); gl.uniform1f(blade.u.hz, L.hz); gl.uniform1f(blade.u.k, L.k); gl.uniform1f(blade.u.N, N); gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 10, N) }; grass(); g.frame(land); gl.uniform1f(u.mode, 1); g.draw(); gl.disable(gl.BLEND)
    })
  }
  return {
    g, pick: -1, resize(w, h) { g.size(w, h) },
    /** The songs that stand in the sky, each with a ring `j`, a place on the circle `a` (0 to 255), a number of plays `n` and a colour `c`. */
    songs(l) { mine = l; if (g.ready) { T.stars.data(RINGS, 4, sky(mine)); wake() } },
    /** The song whose light runs through a point of the window. */
    find(L, x, at, by, reach = 7) {
      if (by > L.hz - 10 * L.k) return null; const dx = at - L.px, dy = by - L.py, u = Math.hypot(dx, dy) / L.k, an = Math.atan2(dy, dx), th = spin(L, x); let best = null, m = reach
      for (const s of mine) { const dr = Math.abs(u - (s.j + .5) * 3.4) * L.k; if (dr >= m) continue; const t = ((an - s.a / 255 * TAU) % TAU + TAU) % TAU, d = Math.hypot(dr, t <= th ? 0 : Math.min(t - th, TAU - t) * u * L.k); if (d < m) { m = d; best = s } }
      return best
    },
    /** L is the layout, with `pole`, radius and arc possibly on their way to another one. */
    draw(f, L, alpha, glow) {
      if (!g.ready || !g.w) return; const key = L.hz * 7 + L.sx * 13 + L.sw * 17 + L.sy; if (g.fresh || key !== cfg) { bake(L); cfg = key; g.fresh = false }
      const u = main.u, run = L.sweep * f.x; g.frame(main); gl.uniform2f(u.pole, L.px, L.py); gl.uniform2f(u.home, L.R0, L.a0); gl.uniform1f(u.hz, L.hz); gl.uniform1f(u.k, L.k); gl.uniform1f(u.A, alpha); gl.uniform1f(u.th, spin(L, f.x)); gl.uniform1f(u.pick, this.pick ?? -1); gl.uniform1f(u.E, f.e); gl.uniform1f(u.F, glow); gl.uniform1f(u.Tm, f.T)
      gl.uniform1f(u.lit, f.calm ? 1 : (.84 + .3 * f.e) * (1 + .05 * Math.sin(f.T * 9) * Math.sin(f.T * 3.1))); gl.uniform4f(u.scr, L.sx, L.sy, L.sw, L.sh); gl.uniform3f(u.C0, f.dye[0], f.dye[1], f.dye[2]); gl.uniform3f(u.C1, f.dye[3], f.dye[4], f.dye[5]); gl.uniform3f(u.C2, f.dye[6], f.dye[7], f.dye[8]); gl.uniform4f(u.tail, run, L.sweep, alpha, 0); g.draw()
    },
    destroy() { g.destroy() },
  }
}
