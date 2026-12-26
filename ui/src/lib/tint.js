// Pigments from a cover, worked out in OKLab.
const lin = c => (c /= 255) <= .04045 ? c / 12.92 : ((c + .055) / 1.055) ** 2.4
export function lab(r, g, b) {
  r = lin(r); g = lin(g); b = lin(b)
  const l = Math.cbrt(.4122214708 * r + .5363325363 * g + .0514459929 * b), m = Math.cbrt(.2119034982 * r + .6806995451 * g + .1073969566 * b), s = Math.cbrt(.0883024619 * r + .2817188376 * g + .6299787005 * b)
  return [.2104542553 * l + .793617785 * m - .0040720468 * s, 1.9779984951 * l - 2.428592205 * m + .4505937099 * s, .0259040371 * l + .7827717662 * m - .808675766 * s]
}
// Worked-out colours are kept between runs, keyed by picture.
const cache = new Map(Object.entries(JSON.parse(localStorage.pig || '{}'))); let keep
export const idOf = u => { const d = decodeURIComponent(u), v = d.match(/\/vi\/([\w-]{11})|file:(~\w+)/); return v ? v[1] ?? v[2] : d.replace(/^.*?https?:\/\/[^/]+\//, '').replace(/=[^=]*$/, '').slice(-60) }
export const known = src => cache.get(idOf(src))
export function image(src) { return new Promise((ok, no) => { const i = new Image(); i.crossOrigin = 'anonymous'; i.onload = () => ok(i); i.onerror = no; i.src = src }) }
let cx
/** Four representative colours, most present first. */
export async function pigments(src) {
  const key = idOf(src); if (cache.has(key)) return cache.get(key)
  let out
  try {
    const im = await image(src); cx ??= new OffscreenCanvas(40, 40).getContext('2d', { willReadFrequently: true })
    cx.clearRect(0, 0, 40, 40); cx.drawImage(im, 0, 0, 40, 40); const d = cx.getImageData(0, 0, 40, 40).data, px = []
    for (let i = 0; i < d.length; i += 4) { const v = Math.max(d[i], d[i + 1], d[i + 2]); if (v > 14) px.push(lab(d[i], d[i + 1], d[i + 2])) }
    if (px.length < 100) throw 0
    // Start far apart so a small vivid area keeps its own colour.
    const dist = (a, b) => (a[0] - b[0]) ** 2 * .6 + ((a[1] - b[1]) ** 2 + (a[2] - b[2]) ** 2) * 4
    const c = [px[px.length >> 1]]; while (c.length < 5) { let best = px[0], far = -1; for (let i = 0; i < px.length; i += 3) { const m = Math.min(...c.map(k => dist(px[i], k))); if (m > far) { far = m; best = px[i] } } c.push(best) }
    let n = []
    for (let r = 0; r < 7; r++) { const s = c.map(() => [0, 0, 0, 0]); for (const p of px) { let b = 0, m = 9; for (let k = 0; k < 5; k++) { const q = dist(p, c[k]); if (q < m) { m = q; b = k } } const t = s[b]; t[0] += p[0]; t[1] += p[1]; t[2] += p[2]; t[3]++ } s.forEach((t, k) => { if (t[3]) c[k] = [t[0] / t[3], t[1] / t[3], t[2] / t[3]] }); n = s.map(t => t[3]) }
    // Presence counts, colourfulness counts more.
    out = c.map((v, i) => ({ v, w: (n[i] / px.length) ** .5 * (.05 + Math.hypot(v[1], v[2])) })).sort((a, b) => b.w - a.w).slice(0, 4).map(x => x.v)
  } catch { out = null }
  if (out) { out = out.map(c => c.map(v => +v.toFixed(3))); cache.set(key, out); clearTimeout(keep); keep = setTimeout(() => { try { localStorage.pig = JSON.stringify(Object.fromEntries([...cache].slice(-3000))) } catch {} }, 1500) } return out
}
const PLAIN = [[.6, -.035, -.05], [.7, -.03, -.03], [.55, .02, -.07], [.75, .03, .02]]
/** Bring colours into a range where the theme's ink stays readable. */
export function wash(p, dark, style) {
  p ??= PLAIN; const vivid = Math.max(...p.map(c => Math.hypot(c[1], c[2])))
  if (style === 'plain') return p.map((_, i) => dark ? [[.13, 0, 0], [.17, 0, 0], [.1, 0, 0], [.21, 0, 0]][i] : [[.93, 0, 0], [.89, 0, 0], [.96, 0, 0], [.86, 0, 0]][i])
  const lo = dark ? .27 : .8, hi = dark ? .5 : .93, cap = dark ? .135 : .1, floor = vivid < .02 ? 0 : dark ? .06 : .04
  const L = p.map(c => c[0]), a = Math.min(...L), b = Math.max(...L)
  return p.map((c, i) => { const h = Math.hypot(c[1], c[2]) || 1e-6, k = Math.min(cap, Math.max(h * 1.15, floor)) / h, t = .5 * (c[0] - a) / Math.max(.08, b - a) + .5 * [.35, .7, .1, 1][i]; return [lo + (hi - lo) * t, c[1] * k, c[2] * k] })
}
/** Hue of the most colourful part, and how colourful it is. */
export function hue(p) { p ??= PLAIN; const c = [...p].sort((a, b) => Math.hypot(b[1], b[2]) - Math.hypot(a[1], a[2]))[0]; return [(Math.atan2(c[2], c[1]) * 180 / Math.PI + 360) % 360, Math.hypot(c[1], c[2])] }
/** Colours for a drawn sleeve: rich enough to stand alone, deep enough for white type. */
export function sleeve(p) { p ??= PLAIN; const L = p.map(c => c[0]), a = Math.min(...L), b = Math.max(...L); return p.map((c, i) => { const h = Math.hypot(c[1], c[2]) || 1e-6, k = Math.min(.17, Math.max(h * 1.4, h < .012 ? 0 : .07)) / h, t = .5 * (c[0] - a) / Math.max(.08, b - a) + .5 * [.45, .8, .15, 1][i]; return [.3 + .36 * t, c[1] * k, c[2] * k] }) }
export const css = (c, L) => `oklab(${(L ?? c[0]).toFixed(3)} ${c[1].toFixed(3)} ${c[2].toFixed(3)})`
/** Any CSS colour as OKLab. */
export function read(col) { cx ??= new OffscreenCanvas(40, 40).getContext('2d', { willReadFrequently: true }); cx.fillStyle = col; cx.fillRect(0, 0, 1, 1); const d = cx.getImageData(0, 0, 1, 1).data; return lab(d[0], d[1], d[2]) }
