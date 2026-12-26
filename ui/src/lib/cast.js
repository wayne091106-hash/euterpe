// Which place suits a song. Colour, tempo and loudness speak for each; the present one keeps its place unless another is clearly better.
import { hue } from './tint.js'
const near = (v, a, b) => Math.max(0, 1 - Math.abs(v - a) / b), soft = v => Math.max(0, Math.min(1, v))
export function cast({ id = '', pig, score }, now, among) {
  const L = pig?.length ? pig.reduce((n, c) => n + c[0], 0) / pig.length : .5, [h, c] = hue(pig), rich = Math.min(1, c / .16), cold = near(h, 255, 80) * Math.min(1, c / .04), warm = Math.max(near(h, 65, 55), near(h, 25, 45)) * Math.min(1, c / .04)
  const bpm = score?.bpm && score.sure > .3 ? score.bpm : 100, slow = soft((118 - bpm) / 46), fast = soft((bpm - 104) / 40), all = score?.loud ?? [], top = Math.max(1e-6, ...all), mean = all.length ? all.reduce((a, b) => a + b, 0) / all.length / top : .55
  // How far the song travels: a quiet opening before a loud end asks for weather, an even one for a room.
  const q = all.length >> 2, part = (a, b) => all.slice(a, b).reduce((x, y) => x + y, 0) / Math.max(1, b - a) / top, rise = all.length > 8 ? soft((Math.max(part(q, q * 2), part(q * 2, q * 3)) - part(0, q)) * 2) : .7
  const p = {
    field: .5 + .3 * soft(1 - L) + .22 * cold + .16 * slow,
    sail: .39 + .34 * slow + .2 * warm + .16 * near(L, .5, .3),
    dome: .4 + .34 * (1 - rich) + .2 * soft(1 - mean) + .14 * slow,
    roof: .51 + .4 * soft((L - .5) / .3) + .24 * fast + .14 * rich,
    rain: .45 + .4 * rise + .18 * fast + .12 * cold,
    ecl: .38 + .3 * rich + .26 * near(L, .62, .25) + .12 * warm,
  }
  // A small preference that belongs to the song itself, so the same song always looks the same and an album does not look alike throughout.
  let k = 0; for (const x of id) k = k * 31 + x.charCodeAt(0) >>> 0; const keys = Object.keys(p).filter(x => among.includes(x)); keys.forEach((x, i) => p[x] += .22 * ((k >>> i * 4 & 15) / 15))
  const best = keys.reduce((a, b) => p[b] > p[a] ? b : a); return keys.includes(now) && p[best] - p[now] < .06 ? now : best
}
