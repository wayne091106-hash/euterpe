// Reads a Google Takeout archive without unpacking it: only the table of contents, the watch history and the playlists are
// touched, piece by piece. Comments, searches, subscriptions and the person's own videos are never opened.
const at = (v, o) => v.getUint32(o, true), two = (v, o) => v.getUint16(o, true), big = (v, o) => Number(v.getBigUint64(o, true)), view = async (f, a, b) => new DataView(await f.slice(a, b).arrayBuffer())
async function contents(f) {
  const from = Math.max(0, f.size - 66000), v = await view(f, from, f.size); let e = v.byteLength - 22; while (e >= 0 && at(v, e) !== 0x06054b50) e--; if (e < 0) return []
  let size = at(v, e + 12), off = at(v, e + 16); if (off === 0xffffffff && e >= 20 && at(v, e - 20) === 0x07064b50) { const o = big(v, e - 12), w = await view(f, o, o + 56); size = big(w, 40); off = big(w, 48) }
  const d = await view(f, off, off + size), l = []; let p = 0
  while (p + 46 <= d.byteLength && at(d, p) === 0x02014b50) {
    const n = two(d, p + 28), x = two(d, p + 30), c = two(d, p + 32); let packed = at(d, p + 20), start = at(d, p + 42), full = at(d, p + 24)
    for (let q = p + 46 + n; q + 4 <= p + 46 + n + x; q += 4 + two(d, q + 2)) if (two(d, q) === 1) { let o = q + 4; if (full === 0xffffffff) { full = big(d, o); o += 8 } if (packed === 0xffffffff) { packed = big(d, o); o += 8 } if (start === 0xffffffff) start = big(d, o) }
    l.push({ name: new TextDecoder().decode(new Uint8Array(d.buffer, p + 46, n)), how: two(d, p + 10), packed, start }); p += 46 + n + x + c
  }
  return l
}
async function open(f, e) { const h = await view(f, e.start, e.start + 30), a = e.start + 30 + two(h, 26) + two(h, 28), s = f.slice(a, a + e.packed).stream(); return e.how === 8 ? s.pipeThrough(new DecompressionStream('deflate-raw')) : s }
const text = s => new Response(s).text()

const MONTHS = 'jan feb mar apr may jun jul aug sep oct nov dec'.split(' '), two12 = (h, w) => /pm|下午|晚上|오후|午後/i.test(w) ? h % 12 + 12 : /中午/.test(w) ? h < 11 ? h + 12 : h : /am|凌晨|清晨|早上|上午|오전|午前/i.test(w) ? h % 12 : h
/** The local time written on a history entry, in the forms the languages of the export use. */
export function moment(s) {
  let m = s.match(/(\d{4})\s*[年/.-]\s*(\d{1,2})\s*[月/.-]\s*(\d{1,2})[日.]?,?\s*([^\d\s]*)\s*(\d{1,2}):(\d\d):(\d\d)/); if (m) return new Date(+m[1], m[2] - 1, +m[3], two12(+m[5], m[4]), +m[6], +m[7]).getTime()
  m = s.match(/(?:([a-z]{3})[a-z]*\.? (\d{1,2})|(\d{1,2}) ([a-z]{3})[a-z]*\.?),? (\d{4}),?\s+(\d{1,2}):(\d\d):(\d\d)\s*([ap]m)?/i); const k = m ? MONTHS.indexOf((m[1] ?? m[4]).toLowerCase()) : -1
  return k < 0 ? 0 : new Date(+m[5], k, +(m[2] ?? m[3]), two12(+m[6], m[9] ?? ''), +m[7], +m[8]).getTime()
}
const plain = s => s.replace(/&#(\d+);/g, (_, n) => String.fromCodePoint(+n)).replace(/&quot;/g, '"').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&nbsp;/g, ' ').replace(/&amp;/g, '&')
/** One entry: when, and for songs also what. Other videos only keep their number, so that a saved song watched on YouTube is found. */
function entry(x) {
  const body = x.slice(x.indexOf('body-1">') + 8, x.indexOf('</div>', x.indexOf('body-1">'))), when = moment(body.replace(/<a .*?<\/a>/gs, ' ')); if (!when) return null
  const l = [...body.matchAll(/<a href="([^"]*)">(.*?)<\/a>/gs)], id = l[0]?.[1].match(/[?&]v=([\w-]{11})/)?.[1] ?? '', song = x.includes('title">YouTube Music<')
  return song ? { at: when, id, song, title: plain(l[0]?.[2] ?? ''), by: plain(l[1]?.[2] ?? '') } : { at: when, id }
}
async function pages(stream, tell) {
  const r = stream.pipeThrough(new TextDecoderStream()).getReader(), out = [], cut = '<div class="outer-cell'; let rest = '', head = true
  for (;;) {
    const { value, done } = await r.read(); rest += value ?? ''; const l = rest.split(cut); rest = done ? '' : l.pop()
    // What stands before the first entry is styles.
    for (const x of l) { if (head) { head = false; continue } const e = entry(x); if (e) out.push(e) } tell?.(out.length); if (done) return out
  }
}
const fromJson = l => l.flatMap(e => { const id = e.titleUrl?.match(/[?&]v=([\w-]{11})/)?.[1] ?? '', when = Date.parse(e.time); if (!when) return []; const song = e.header === 'YouTube Music' || !!e.titleUrl?.includes('music.youtube.com'); return [song ? { at: Math.floor(when / 1000) * 1000, id, song, title: (e.title ?? '').replace(/^(Watched |已觀看|觀看了|看了|已观看)\s*/, '').replace(/^[「:：\s]+|[」\s]+$/g, '').replace(/ を視聴しました$/, ''), by: e.subtitles?.[0]?.name ?? '' } : { at: Math.floor(when / 1000) * 1000, id }] })
/** Each play with the seconds until the next thing was started: the only trace of how long it was heard. */
function pack(l) { l.sort((a, b) => a.at - b.at); const plays = [], other = []; l.forEach((e, i) => { if (!e.id) return; const gap = i + 1 < l.length ? Math.round((l[i + 1].at - e.at) / 1000) : null; e.song ? plays.push([e.id, e.title, e.by, e.at, gap]) : other.push([e.id, e.at, gap]) }); return { plays, other } }
function rows(s) { const out = []; let r = [''], q = false; for (let i = 0; i < s.length; i++) { const c = s[i]; if (q) { if (c !== '"') r[r.length - 1] += c; else if (s[i + 1] === '"') { r[r.length - 1] += c; i++ } else q = false } else if (c === '"') q = true; else if (c === ',') r.push(''); else if (c === '\n') { out.push(r); r = [''] } else if (c !== '\r') r[r.length - 1] += c } if (r.length > 1 || r[0]) out.push(r); return out }
const song = i => /^[\w-]{11}$/.test(i), list = (name, s) => [name.split('/').pop().replace(/\.csv$/i, '').replace(/-(videos|影片|视频|動画)$/i, '').replace(/\(\d+\)$/, ''), rows(s.replace(/^\ufeff/, '')).slice(1).map(r => [(r[0] ?? '').trim(), Date.parse(r[1]) || 0]).filter(r => song(r[0]))]

/** What the file holds that is about music, or null when it is something else. `tell` hears how many entries were read. */
export async function takeout(f, tell) {
  if (/\.zip$/i.test(f.name)) {
    const l = (await contents(f)).filter(e => /youtube/i.test(e.name)), has = r => l.filter(e => r.test(e.name)), got = { plays: [], other: [], lists: [], saved: [] }
    const h = has(/(watch.?history|觀看(記錄|紀錄)|观看(记录|历史)|視聴履歴|再生履歴)[^/]*\.(html|json)$/i).filter(e => !/(search|搜尋|搜索|検索)[^/]*$/i.test(e.name)); let all = []
    for (const e of h) all = all.concat(/json$/i.test(e.name) ? fromJson(JSON.parse(await text(await open(f, e)))) : await pages(await open(f, e), tell)); Object.assign(got, pack(all))
    for (const e of has(/(playlists?|播放清單|播放列表|再生リスト)\/[^/]+\.csv$/i)) { const s = await text(await open(f, e)), first = s.slice(0, 80).split(/\r?\n/)[0]; if (/^\ufeff?"?(video id|影片 id|视频 id|動画 id)/i.test(first)) got.lists.push(list(e.name, s)) }
    for (const e of has(/(music library songs|[^/]*library songs)\.csv$/i)) got.saved.push(...rows((await text(await open(f, e))).replace(/^\ufeff/, '')).slice(1).filter(r => song(r[0])).map(r => [r[0], r[1] ?? '', r[2] ?? '', r[3] ?? '']))
    return got.plays.length || got.lists.length || got.saved.length ? got : { empty: true }
  }
  if (/\.html?$/i.test(f.name)) { if (!(await f.slice(0, 200000).text()).includes('outer-cell')) return null; return { ...pack(await pages(f.stream(), tell)), lists: [], saved: [] } }
  if (/\.json$/i.test(f.name)) { const s = await f.text(); if (!s.trimStart().startsWith('[')) return null; let j; try { j = JSON.parse(s) } catch { return null } return j.some?.(e => e.titleUrl && e.time) ? { ...pack(fromJson(j)), lists: [], saved: [] } : null }
  if (/\.csv$/i.test(f.name)) { const s = await f.text(); return /^\ufeff?"?(video id|影片 id|视频 id|動画 id)"?,[^,\r\n]*(\r?\n|$)/i.test(s) ? { plays: [], other: [], lists: [list(f.name, s)], saved: [] } : null }
  return null
}
