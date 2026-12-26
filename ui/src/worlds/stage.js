// The stage of the drawn places. A place brings its layout, what it bakes once and one shader; cover, colours, clock and window come from here.
import { VS, HD, glass, clamp } from './core.js'
import { image } from '../lib/tint.js'
import { part } from '../lib/frame.js'
/**
 * X is how far the song has come, T seconds of playing, E the loudness here, L 1 in light mode, scr the picture in CSS pixels.
 * C0 to C3 are the colours of the cover from dark to light, `cov` the cover stretched to a square, `bk` what the place baked.
 */
const PRE = HD + `uniform float X,T,E,L;uniform vec4 scr;uniform vec3 C0,C1,C2,C3;uniform sampler2D cov,bk;
vec3 tone(vec3 x){return clamp((x*(2.51*x+.03))/(x*(2.43*x+.59)+.14),0.,1.);}
vec3 covAt(vec2 u,float lod){return lin(textureLod(cov,clamp(u,.02,.98),lod).rgb);}
`
const SIDE = 512, made = new Map()
/** Compiles a place without showing it. The browser keeps the result on disk, so the seconds this takes come once and never while somebody waits. */
export function ready(place) {
  if (!made.has(place)) made.set(place, new Promise(done => {
    const g = glass(document.createElement('canvas'), g => { g.program(VS, PRE + place.main, []); if (place.bake) g.program(VS, PRE + place.bake, []) }, () => {}, 1); if (!g) return done()
    const look = setInterval(() => { if (g.ready || g.dead) { clearInterval(look); g.destroy(); done() } }, 60); setTimeout(() => { clearInterval(look); done() }, 20000)
  }))
  return made.get(place)
}
export function stage(cv, place, wake) {
  let main, once, cover, baked, was = null, plan = null, want = '', since = 0, moving = false
  const c = document.createElement('canvas'), cx = c.getContext('2d'), a = document.createElement('canvas'), b = document.createElement('canvas'); for (const x of [c, a, b]) x.width = x.height = SIDE; const ax = a.getContext('2d'), bx = b.getContext('2d'); cx.fillRect(0, 0, SIDE, SIDE); ax.fillRect(0, 0, SIDE, SIDE); bx.fillRect(0, 0, SIDE, SIDE)
  const g = glass(cv, g => {
    main = g.program(VS, PRE + place.main, []); once = place.bake ? g.program(VS, PRE + place.bake, []) : null; cover = g.texture(0, { mip: true }); baked = g.texture(1); cover.put(c)
    return g => { for (const o of [main, once]) if (o) { g.gl.useProgram(o.p); g.gl.uniform1i(at(o, 'cov'), 0); g.gl.uniform1i(at(o, 'bk'), 1) } was = null }
  }, wake, place.most ?? 3.2e6); if (!g) return null
  const { gl } = g, at = (o, n) => n in o.u ? o.u[n] : (o.u[n] = gl.getUniformLocation(o.p, n))
  function set(o, f, L, light, live, playing) {
    // A place with a beat does not come to rest inside its flash.
    const n = place.beat, T = n && !playing && f.T % n[0] < n[1] ? f.T - f.T % n[0] + n[1] : f.T
    const u = n => at(o, n); g.frame({ p: o.p, u: { R: u('R'), S: u('S') } }); gl.uniform1f(u('X'), f.x); gl.uniform1f(u('T'), T); gl.uniform1f(u('E'), f.calm ? .5 : f.e); gl.uniform1f(u('L'), light); gl.uniform4f(u('scr'), L.x, L.y, L.w, L.h)
    for (let i = 0; i < 4; i++) gl.uniform3f(u('C' + i), f.dye[i * 3], f.dye[i * 3 + 1], f.dye[i * 3 + 2]); place.uni?.(gl, u, L, f.x); gl.uniform1f(u('V'), live)
  }
  return {
    g, resize(w, h) { g.size(w, h) },
    /** Puts a cover on the stage; the one before it fades out. */
    async show(src, ratio, own = ratio) {
      const k = src + ratio + own; if (k === want) return; want = k; let im; try { im = await image(src) } catch { return } if (want !== k || g.dead) return
      const from = part(im, own, ratio); ax.globalAlpha = 1; ax.drawImage(c, 0, 0); bx.drawImage(im, ...from, 0, 0, SIDE, SIDE); since = performance.now(); moving = true; wake()
    },
    get busy() { return moving },
    draw(f, L, light, live = 0, playing = true) {
      if (!g.ready || !g.w) return
      if (moving) { const k = f.calm ? 1 : clamp((f.now - since) / 420); cx.globalAlpha = 1; cx.drawImage(a, 0, 0); cx.globalAlpha = k; cx.drawImage(b, 0, 0); cover.put(c); if (k === 1) moving = false }
      if (once && (g.fresh || L !== plan || light !== was)) { g.bake(baked, cv.width, cv.height, () => { set(once, f, L, light, live, playing); g.draw() }, false); plan = L; was = light } g.fresh = false
      set(main, f, L, light, live, playing); g.draw()
    },
    destroy() { g.destroy() },
  }
}
