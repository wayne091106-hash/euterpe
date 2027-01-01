// What the worlds share on the player side: the clock, seeking, the keys, the lyrics, the pull to close and the frame loop.
import { untrack } from 'svelte'
import { s, ui, t, skip, seek, clock, mmss, wide, volume, loud, mobile, frame as shape } from '../lib/store.svelte.js'
import { script } from '../lib/i18n.js'
import { unseen } from '../lib/sight.svelte.js'
import { drag, Spring, calm } from '../lib/spring.js'
import { four, swell, level } from '../lib/glow.js'
import { light, clamp } from './core.js'
/**
 * `draw(f)` is called with one record that is reused for every frame. `busy(f)` tells whether this moment needs every frame of the screen;
 * otherwise about thirty a second are drawn while playing, one a second in calm mode, and none while paused and still.
 */
export function desk({ p, draw, busy = () => false, onpull, onrelease, slow = 32, home = 'flood' }) {
  const n = $derived(s.now), tr = $derived(n.track), playing = $derived(n.time.playing), dur = $derived(n.time.dur || (tr?.dur ?? 0) * 1000), L = $derived(s.lyrics)
  const timed = $derived(L?.synced ? L.lines.filter(l => l.text) : []), plain = $derived(L && !L.synced ? L.lines ?? [] : []), lang = $derived(script(tr?.name ?? '', ui.lang)), llang = $derived(script((timed.length ? timed : plain).slice(0, 24).map(l => l.text).join(''), ui.lang)), power = $derived(swell(s.score?.loud))
  let held = $state(null), cur = $state(-1), lab = $state('0:00'), words = $state(false), root = $state()
  const f = { now: 0, dt: 0, T: 0, ms: 0, u: 0, q: 0, x: 0, v: 0, open: 0, text: 0, line: 0, turn: 1e9, e: .5, held: false, calm: false, dye: new Float32Array(12) }
  let raf = 0, timer = 0, last = 0, sec = -1, id = '', u0 = 0, fol = 0, was = false, turnAt = -1e9, dyeAt = -1e9, lineAt = -1e9, gone = false, jump = new Spring(0, 'seek', () => wake(), .0004); const from = new Float32Array(12), to = new Float32Array(12), lay = c => c.forEach((v, i) => light(v, to, i * 3)); lay(four(null)); f.dye.set(to)
  $effect(() => { const g = s.pig; if (!g && s.now.track) return; from.set(f.dye); lay(four(g)); dyeAt = id ? performance.now() : -1e9; wake() })
  function frame(now) {
    raf = 0; if (gone || unseen()) return; f.calm = calm(); f.dt = Math.min(100, now - last); last = now; f.now = now; if (playing && !f.calm) f.T += f.dt / 1000
    const pos = held ?? clock(), u = dur ? clamp(pos / dur) : 0; f.ms = pos
    if (tr?.id !== id) { if (id) { turnAt = now; jump.set(f.q - u); jump.to(0, { kind: home, velocity: 0 }) } id = tr?.id; fol = u0 = u }
    else if (held !== null) { if (!was) { fol = f.q; jump.set(0) } fol += (u - fol) * (f.calm ? 1 : 1 - Math.exp(-f.dt / 45)) }
    else if (was || Math.abs(u - u0) * dur > 1600) { jump.set(f.q - u); jump.to(0, { kind: Math.abs(f.q - u) > .1 ? 'flood' : 'seek', velocity: 0 }) }
    was = f.held = held !== null; u0 = u; const q = clamp(f.held ? fol : u + jump.value); f.v = (q - f.q) / Math.max(4, f.dt) * 1000; f.q = q; f.u = u; f.open = 1 - (1 - clamp(p())) ** 2; f.x = q * f.open; f.text = clamp((p() - .45) / .55); f.turn = now - turnAt
    const k = f.calm ? 1 : clamp((now - dyeAt) / 420), e = k * k * (3 - 2 * k); if (k < 1 || dyeAt) { for (let i = 0; i < 12; i++) f.dye[i] = from[i] + (to[i] - from[i]) * e; if (k === 1) dyeAt = 0 }
    f.e += (level(power, q) - f.e) * (1 - Math.exp(-f.dt / 180)); const z = Math.floor(pos / 1000); if (z !== sec) { sec = z; lab = mmss(pos) }
    let a = 0, b = timed.length; const ms = pos + 160; while (a < b) { const c = (a + b) >> 1; timed[c].at <= ms ? a = c + 1 : b = c } if (a - 1 !== cur) { cur = a - 1; lineAt = now } f.line = now - lineAt
    draw(f); plan(f.held || !!jump.f || k < 1 || f.turn < 700 || (p() > 0 && p() < 1) || busy(f))
  }
  const plan = quick => { if (gone) return; if (quick) { if (timer) { clearTimeout(timer); timer = 0 } raf ||= requestAnimationFrame(frame) } else if (playing && !timer && !raf) timer = setTimeout(() => { timer = 0; raf ||= requestAnimationFrame(frame) }, f.calm ? 1000 - f.ms % 1000 : slow - 7) }
  const wake = () => plan(true)
  $effect(() => { const v = () => { last = 0; wake() }; document.addEventListener('visibilitychange', v); untrack(wake); return () => { gone = true; document.removeEventListener('visibilitychange', v); cancelAnimationFrame(raf); clearTimeout(timer); jump.stop(); s.hold = false } })
  $effect(() => { n.time; tr?.id; p(); held; timed; ui.motion; words; wake() })
  $effect(() => { if (!root) return; let touch = false; return drag(root, { slop: 8, start: e => { touch = e.pointerType === 'touch'; return !e.target.closest('button,[role=slider],[data-seek],.sheet,iframe') }, move: (dx, dy) => { if (dy > Math.abs(dx) || p() < 1) onpull(dy) }, end: ({ on, dx, dy, vx, vy }) => { if (!on) return; if (touch && p() >= 1 && Math.abs(dx) > 110 && Math.abs(dx) > Math.abs(dy) * 1.6) return skip(dx < 0 ? 1 : -1); onrelease(dy, vy) } }) })
  // The wheel turns the level, with Shift it goes through the song. Fine steps of a touchpad are added up first.
  $effect(() => { if (!root || mobile) return; let sum = 0; const w = e => { if (e.ctrlKey || p() < 1 || e.target.closest?.('.roll,iframe')) return; e.preventDefault(); const v = e.deltaY || e.deltaX; if (sum * v < 0) sum = 0; sum += v; const n = Math.trunc(sum / 50); if (!n) return; sum -= n * 50; if (e.shiftKey) seek(clock() - Math.sign(n) * 5000); else volume(loud() - Math.max(-2, Math.min(2, n)) * .02) }; root.addEventListener('wheel', w, { passive: false }); return () => root?.removeEventListener('wheel', w) })
  /** Take hold of the world's own clock. `at(x, y)` turns a place in the window into a place in the song, 0 to 1. */
  function seize(e, at) {
    if (e.button || !dur) return; e.stopPropagation(); e.preventDefault(); const el = e.currentTarget; el.focus?.({ preventScroll: true }); el.setPointerCapture(e.pointerId); s.hold = true; const get = e => held = clamp(at(e.clientX, e.clientY)) * dur; get(e)
    const up = () => { el.removeEventListener('pointermove', get); el.removeEventListener('pointerup', up); el.removeEventListener('pointercancel', up); s.hold = false; const to = Math.round(held); Promise.resolve(seek(to)).catch(() => {}).finally(() => setTimeout(() => held = null, 60)) }
    el.addEventListener('pointermove', get); el.addEventListener('pointerup', up); el.addEventListener('pointercancel', up)
  }
  const key = e => { if (e.ctrlKey || e.metaKey || e.altKey) return; const d = { ArrowRight: 5000, ArrowUp: 5000, ArrowLeft: -5000, ArrowDown: -5000, PageUp: 30000, PageDown: -30000 }[e.key], to = d ? clock() + d : e.key === 'Home' ? 0 : e.key === 'End' ? dur - 3000 : null; if (to === null || !dur) return; e.preventDefault(); e.stopPropagation(); seek(Math.round(clamp(to, 0, dur - 500))) }
  return {
    f, wake, seize, set root(v) { root = v }, get root() { return root }, get n() { return n }, get tr() { return tr }, get playing() { return playing }, get dur() { return dur }, get held() { return held }, get cur() { return cur }, get lab() { return lab }, get end() { return mmss(dur) }, get timed() { return timed }, get plain() { return plain }, get lang() { return lang }, get llang() { return llang }, get square() { return this.ratio === 1 }, get ratio() { return n.embed ? shape() : wide(tr) ? 16 / 9 : 1 }, get seat() { return n.embed },
    get now() { return timed[Math.max(0, cur)]?.text ?? '' }, get then() { return timed[Math.max(0, cur) + 1]?.text ?? '' }, get none() { return !!L && !timed.length && !plain.length }, get words() { return words && (timed.length > 0 || plain.length > 0) }, set words(v) { words = v }, get has() { return timed.length > 0 || plain.length > 0 },
    get slider() { return { role: 'slider', tabindex: 0, 'aria-label': t('seek'), 'aria-valuemin': 0, 'aria-valuemax': Math.round(dur / 1000), 'aria-valuenow': Math.round((held ?? n.time.pos) / 1000), 'aria-valuetext': `${lab} / ${mmss(dur)}`, onkeydown: key } },
  }
}
/** Letters as they take room: a CJK letter counts one, a Latin one about half. */
export const room = x => { let n = 0; for (const c of x ?? '') n += c.codePointAt(0) > 0x2e7f ? 1 : .55; return n }
/** Follows the size of an element. */
export function measure(el, fn) { const o = new ResizeObserver(() => fn(el.clientWidth, el.clientHeight)); o.observe(el); fn(el.clientWidth, el.clientHeight); return () => o.disconnect() }
/** Carries a picture from the bar to its own place and back, following p. Call it from an effect; `reset` after a new layout. */
export function flight() {
  let from = null
  return { reset() { from = null }, /** The official player finds its own way: then `still` keeps the frame where it ends. */ move(el, p, r = 0, still = false) {
    if (still) { el.style.transform = el.style.clipPath = ''; from = null; return }
    if (!from) { const w = el.offsetWidth, h = el.offsetHeight; if (!w || !h) return; el.style.transform = ''; const a = document.querySelector('[data-fly]')?.getBoundingClientRect(), b = el.getBoundingClientRect(); from = a?.width ? [a.left + a.width / 2 - b.left - w / 2, a.top + a.height / 2 - b.top - h / 2, a.height / h, Math.max(0, (w - h * a.width / a.height) / 2)] : [0, 40, .9, 0] }
    const q = 1 - p; el.style.transform = q ? `translate3d(${from[0] * q}px,${from[1] * q}px,0) scale(${from[2] + (1 - from[2]) * p})` : ''; el.style.clipPath = q > .001 ? `inset(${-9 * p}px ${from[3] * q - 9 * p}px round ${r + 8 * q}px)` : ''
  } }
}
/** The largest type size at which a text keeps to a number of lines in a width. */
export const fit = (x, width, max, min, lines = 1, space = 1.04) => clamp(width * lines * (lines > 1 ? .88 : .98) / Math.max(1, room(x) * space), min, max)
/** Keeps the sung line of a scrolling text in view, and leaves the reader alone for a while after they scroll. */
export function follow(box, d) { let free = 0, first = true, size = $state(0); const o = new ResizeObserver(() => { first = true; size++ }); o.observe(box); const run = new Spring(0, 'line', v => box.scrollTop = v, .4), w = () => { free = Date.now() + 4000; run.stop() }; box.addEventListener('wheel', w, { passive: true }); box.addEventListener('pointerdown', w); const stop = $effect.root(() => { $effect(() => { size; const i = d.cur; if (!d.timed.length || !box.clientHeight || Date.now() < free) return; const e = box.querySelectorAll('[data-l]')[Math.max(0, i)]; if (!e) return; const to = Math.max(0, Math.min(box.scrollHeight - box.clientHeight, e.getBoundingClientRect().top - box.getBoundingClientRect().top + box.scrollTop + e.offsetHeight / 2 - box.clientHeight * .42)); if (first) run.set(to); else { if (!run.f) run.value = box.scrollTop; run.to(to) } first = false }) }); return () => { stop(); o.disconnect(); run.stop(); box.removeEventListener('wheel', w); box.removeEventListener('pointerdown', w) } }
