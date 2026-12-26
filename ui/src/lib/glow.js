// What the players read from a song: four colours in order of light, and its loudness as a smooth line.
const ch = c => Math.hypot(c[1], c[2]), at = (c, L, k, f = 0) => { const h = ch(c) || 1e-6, v = Math.min(k, Math.max(f, h * 1.25)); return [L, c[1] / h * v, c[2] / h * v] }
const turn = (c, a) => [c[0], c[1] * Math.cos(a) - c[2] * Math.sin(a), c[1] * Math.sin(a) + c[2] * Math.cos(a)]
/** Four colours chosen as a set: near black, deep, body, near white, with one shift of hue between dark and light. */
export function four(p) {
  if (!p) return [[.155, .002, -.012], [.40, .004, -.03], [.73, .01, .02], [.955, .002, .008]]
  const v = [...p].sort((a, b) => ch(b) * (1 - Math.abs(b[0] - .62)) - ch(a) * (1 - Math.abs(a[0] - .62))); if (ch(v[0]) < .025) return [[.155, 0, -.004], [.40, 0, -.006], [.73, .001, .006], [.955, .001, .008]]
  const body = v[0], ang = (a, b) => Math.abs(Math.atan2(a[1] * b[2] - a[2] * b[1], a[1] * b[1] + a[2] * b[2])); let deep = v.slice(1).filter(c => ch(c) > .022).sort((a, b) => ang(b, body) - ang(a, body))[0]
  if (!deep || ang(deep, body) < .5) { const h = Math.atan2(body[2], body[1]); deep = turn(body, h > -.9 && h < 1.9 ? -1.15 : .75) }
  return [at(deep, .165, .032, .018), at(deep, .40, .085, .045), at(body, .735, .125, .07), at(turn(body, .12), .955, .028, .014)]
}
/** Loudness smoothed to the pace of a phrase, 0 to 1. */
export function swell(l) { if (!l?.length) return null; const n = l.length, g = i => l[Math.max(0, Math.min(n - 1, i))], a = l.map((_, i) => { let s = 0, w = 0; for (let k = -6; k <= 6; k++) { const q = Math.exp(-k * k / 14); s += q * g(i + k); w += q } return s / w }), o = [...a].sort((x, y) => x - y), lo = o[n * .05 | 0], hi = o[n * .97 | 0]; return a.map(v => Math.max(0, Math.min(1, (v - lo) / Math.max(1, hi - lo)))) }
export const level = (w, u) => { if (!w) return .5; const x = Math.max(0, Math.min(w.length - 1.001, u * (w.length - 1))), i = x | 0; return w[i] + (w[i + 1] - w[i]) * (x - i) }
