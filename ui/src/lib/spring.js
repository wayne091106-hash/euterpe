// Closed-form springs: the path depends only on elapsed time, so every refresh rate moves alike.
export const K = { press: [1218, 69.8], control: [632, 45.2], pop: [504, 44.9], fold: [247, 31.4], shut: [420, 41], flick: [273, 28.4], line: [158, 25.1], seek: [131, 22.8], flood: [14, 7.6], reorder: [322, 35.9], toy: [247, 22] }
function solve(k, c, x0, v0) {
  const w = Math.sqrt(k), z = c / (2 * w)
  if (z > .995) { const b = v0 + w * x0; return t => { const e = Math.exp(-w * t); return [e * (x0 + b * t), e * (b - w * (x0 + b * t))] } }
  const d = w * Math.sqrt(1 - z * z), a = z * w, b = (v0 + a * x0) / d
  return t => { const e = Math.exp(-a * t), cs = Math.cos(d * t), sn = Math.sin(d * t); return [e * (x0 * cs + b * sn), e * ((b * d - a * x0) * cs - (x0 * d + a * b) * sn)] }
}
const live = new Set(); let raf = 0, last = 0
function loop(now) {
  const jump = now - last > 500; last = now
  for (const s of live) { if (jump && s.f && now - s.at > 900) s.set(s.target); else s.step(now) }
  raf = live.size ? requestAnimationFrame(loop) : 0
}
export const calm = () => document.documentElement.dataset.motion === 'off' || matchMedia('(prefers-reduced-motion: reduce)').matches
export class Spring {
  constructor(value, kind, draw, rest = .3) { this.value = this.target = value; this.kind = kind; this.draw = draw; this.velocity = 0; this.rest = rest }
  set(v) { this.value = this.target = v; this.velocity = 0; this.f = null; live.delete(this); this.draw(v) }
  to(v, { kind = this.kind, velocity = this.velocity } = {}) {
    if (calm()) return this.set(v)
    if (v === this.target && this.f) return
    this.at = performance.now(); this.target = v; this.f = solve(...K[kind], this.value - v, velocity); live.add(this)
    if (!raf) { last = this.at; raf = requestAnimationFrame(loop) }
  }
  step(now) {
    const [x, v] = this.f(Math.max(0, now - this.at) / 1000); this.velocity = v
    if (Math.abs(x) < this.rest && Math.abs(v) < this.rest * 6) return this.set(this.target)
    this.value = this.target + x; this.draw(this.value)
  }
  stop() { this.f = null; live.delete(this) }
}
/** Pointer drag with release velocity, px per second. */
export function drag(el, { start, move, end, slop = 4 }) {
  const down = e => {
    if (e.button) return
    const t = start?.(e); if (t === false) return
    let on = false, p = [[performance.now(), e.clientX, e.clientY]]; const x0 = e.clientX, y0 = e.clientY
    const mv = e => {
      if (!on && Math.hypot(e.clientX - x0, e.clientY - y0) < slop) return
      if (!on) { on = true; try { el.setPointerCapture(e.pointerId) } catch {} }
      p.push([performance.now(), e.clientX, e.clientY]); if (p.length > 6) p.shift(); move(e.clientX - x0, e.clientY - y0, e)
    }
    const up = e => {
      removeEventListener('pointermove', mv); removeEventListener('pointerup', up); removeEventListener('pointercancel', up)
      const a = p[0], b = p.at(-1), dt = Math.max(.008, (b[0] - a[0]) / 1000), still = performance.now() - b[0] > 80
      end?.({ on, dx: e.clientX - x0, dy: e.clientY - y0, vx: still ? 0 : (b[1] - a[1]) / dt, vy: still ? 0 : (b[2] - a[2]) / dt })
      if (on) addEventListener('click', e => { e.stopPropagation(); e.preventDefault() }, { capture: true, once: true, signal: AbortSignal.timeout(60) })
    }
    addEventListener('pointermove', mv); addEventListener('pointerup', up); addEventListener('pointercancel', up)
  }
  el.addEventListener('pointerdown', down); return () => el.removeEventListener('pointerdown', down)
}
