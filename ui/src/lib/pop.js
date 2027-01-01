// How everything that floats comes and goes: it grows out of its place, gives a little, and leaves the same way, faster.
import { calm } from './spring.js'
const out = t => 1 - (1 - t) ** 3, give = t => { const a = 1 - Math.exp(-6.5 * t) * Math.cos(7.2 * t); return a / (1 - Math.exp(-6.5) * Math.cos(7.2)) }
export const rise = (node, { x = 0, y = 14, s = .96, ms = 420 } = {}) => ({ duration: calm() ? 0 : ms, easing: give, css: (t, u) => `opacity:${Math.min(1, t * 2.2)};transform:translate(${x * u}px,${y * u}px) scale(${s + (1 - s) * t})` })
export const sink = (node, { x = 0, y = 10, s = .97, ms = 190 } = {}) => ({ duration: calm() ? 0 : ms, easing: out, css: (t, u) => `opacity:${t};transform:translate(${x * u}px,${y * u}px) scale(${s + (1 - s) * t})` })
export const seen = (node, { ms = 180, delay = 0 } = {}) => ({ duration: calm() ? 0 : ms, delay: calm() ? 0 : delay, css: t => `opacity:${t}` })
/** Room that opens for something and closes again, so its neighbours slide instead of jumping. */
export const wide = (node, { ms = 380 } = {}) => { const w = node.offsetWidth; return { duration: calm() ? 0 : ms, easing: out, css: t => `width:${w * t}px;opacity:${Math.max(0, t * 1.6 - .6)};overflow:hidden` } }
