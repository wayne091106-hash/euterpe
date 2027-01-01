// The picture inside a cover. Films are often stored as a square with bars above and below, and square sleeves as a film with bars left and right; the bars can have any colour.
const W = 72; let cx
const far = (p, i, m) => Math.max(Math.abs(p[i] - m[0]), Math.abs(p[i + 1] - m[1]), Math.abs(p[i + 2] - m[2]))
/** `at(k, j)` is the j-th point of the k-th line from the edge; the answer is how many lines belong to the bar. */
function run(p, at, lines, n, dark) {
  const mean = k => { const m = [0, 0, 0]; for (let j = 0; j < n; j++) { const i = at(k, j); m[0] += p[i]; m[1] += p[i + 1]; m[2] += p[i + 2] } return m.map(v => v / n) }, m0 = mean(0), black = Math.max(...m0) < 24
  const bad = k => { let off = 0; for (let j = 0; j < n; j++) if (far(p, at(k, j), m0) > (black ? 18 : 11)) off++; return off > n * (black ? .02 : .05) }
  // A thin line across a black bar, such as a player's progress, does not end it. Neither does the row where bar and picture meet.
  let k = 0; for (; k < lines; k++) if (bad(k)) { if (black && k > 1 && k + 2 < lines && !(bad(k + 1) && bad(k + 2))) continue; break } if (black && k && k < lines && Math.max(...mean(k)) < 44) k += .5
  // Behind the bar the picture begins at once and over its whole width. Only the black bars of a film may run into a dark picture.
  if (k && k < lines && !(black && dark)) { const l = Math.min(lines - 1, Math.ceil(k) + 1); let on = 0; for (let j = 0; j < n; j++) if (far(p, at(l, j), m0) > (black ? 7 : 12)) on++; if (on < n * (black ? .4 : .62)) k = 0 }
  return { k, m: m0 }
}
const pair = (a, b, n) => { const m = Math.min(a.k, b.k), dark = Math.max(...a.m, ...b.m) < 24; return m >= n * .02 && Math.abs(a.k - b.k) <= Math.max(1, n * (dark ? .06 : .035)) && Math.max(...a.m.map((v, i) => Math.abs(v - b.m[i]))) < 26 ? (dark ? Math.max(a.k, b.k) : (a.k + b.k) / 2) / n : 0 }
/** Width divided by height of what is really shown. */
export function shape(img, film) {
  const a = img.naturalWidth / img.naturalHeight, H = Math.max(24, Math.round(W / a)); cx ??= new OffscreenCanvas(W, 96).getContext('2d', { willReadFrequently: true }); cx.canvas.height = H; cx.drawImage(img, 0, 0, W, H); const p = cx.getImageData(0, 0, W, H).data
  const at = (x, y) => (y * W + x) * 4, y = pair(run(p, (k, j) => at(j, k), H >> 1, W, film), run(p, (k, j) => at(j, H - 1 - k), H >> 1, W, film), H)
  const near = r => { for (const v of [16 / 9, 4 / 3, 1]) if (Math.abs(r / v - 1) < .055) return v; return r }
  if (y) return y < .36 ? near(a / (1 - 2 * y)) : a
  const x = pair(run(p, (k, j) => at(k, j), W >> 1, H, false), run(p, (k, j) => at(W - 1 - k, j), W >> 1, H, false), W); const r = a * (1 - 2 * x); return x && x < .36 ? r < .99 ? r : near(r) : a
}
/** The shape of the film frame a square sleeve lies in: small thumbnails put that frame between two more bars. */
export const frame = (img, r) => { const a = img.naturalWidth / img.naturalHeight; if (r > 1.3 || Math.abs(a - 4 / 3) > .02) return a; try { return Math.max(a, shape(img, true)) } catch { return a } }
/** How much a picture has to grow so that what is really shown fills a box of the shape `b`. The picture has the shape `a`, the frame in it `f`, and what is shown in that `r`. */
export const grow = (a, r, b, f = a) => { const w = a > b ? a : b, h = a > b ? 1 : b / a, fw = f < a ? w * f / a : w, fh = f > a ? h * a / f : h, iw = r < f ? fw * r / f : fw, ih = r > f ? fh * f / r : fh; return Math.max(1, b / iw, 1 / ih) * (Math.abs(a - r) > .03 ? 1.012 : 1) }
/** The largest part of a picture that shows no bar and has the shape `b`. */
export const part = (im, r, b) => { const w = im.naturalWidth, h = im.naturalHeight, a = w / h, cw = (r < a ? h * r : w) * (Math.abs(a - r) > .03 ? .988 : 1), ch = (r > a ? w / r : h) * (Math.abs(a - r) > .03 ? .988 : 1), sw = Math.min(cw, ch * b), sh = Math.min(ch, cw / b); return [(w - sw) / 2, (h - sh) / 2, sw, sh] }
