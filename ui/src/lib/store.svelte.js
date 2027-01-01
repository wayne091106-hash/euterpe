import { SvelteMap } from 'svelte/reactivity'
import { invoke, Channel, convertFileSrc } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { words, guess, tables } from './i18n.js'
import { pigments, image, idOf } from './tint.js'
import { shape } from './frame.js'
import { cast } from './cast.js'
import { away } from './sight.svelte.js'
export const s = $state({
  now: { track: null, time: { pos: 0, dur: 0, playing: false, waiting: false, loaded: 0 }, liked: false, repeat: 'off', shuffle: false, speed: 1, volume: .8, sleep: null, embed: false, error: null, next: null, rev: 0 },
  set: null, liked: new Set(), lists: [], page: { name: 'today' }, back: [], full: false, side: false, focus: null, toast: null, menu: null, ask: null, lyrics: null, pig: null, score: null, cap: null, hold: false, job: null, account: null, libRev: 0, homeRev: 0, q: { at: 0, list: [], rev: -1 }, aside: [], cloud: null, copied: [], start: 0, typed: '', seat: null, hearing: null, disk: null, drag: { on: false, sound: false, at: -1e9 }, held: null, lit: true, flick: null, vol: null,
  narrow: innerWidth < 760, mini: false, drill: null, words: false, near: false, dir: 0, dock: false, tuck: false, best: { id: null, ids: new Set(), auto: true }, renew: null, downloads: { jobs: [], done: [], saved: [], bytes: 0 }, savedIds: new Set(), found: null, sheet: false, world: 'field', u: 1, tall: false, sysDark: matchMedia('(prefers-color-scheme: dark)').matches,
})
const UI = { theme: 'auto', mode: 'dark', redraw: true, lang: guess(), vert: true, motion: true, sky: 'auto', found: [], tap: 'list' }
export const THEMES = ['field', 'sail', 'ecl', 'rain', 'dome', 'roof', 'plain']
export const ui = $state({ ...UI })
export const dark = () => (ui.mode === 'auto' ? s.sysDark : ui.mode === 'dark')
export const t = (k, ...a) => { const w = words(ui.lang)[k] ?? k; if (!a.length) return w; const s = w.replace(/\{(\d)\}/g, (_, i) => a[i]); return ui.lang === 'en' ? s.replace(/(^|[^\d.,])1 (song|play|day)s\b/g, '$11 $2') : s }
export const api = (name, args = {}) => invoke('api', { name, args })
export const art = (url, size = 480) => url ? convertFileSrc(`${size}/${url}`, 'cover') : ''
/** What is really shown on each cover, as width divided by height. Read once from the picture and kept. */
const shapes = new SvelteMap(JSON.parse(localStorage.getItem('shapes3') ?? '[]')), film = c => /ytimg\.com/.test(c)
export const shapeOf = t => { const c = t?.cover; return c ? shapes.get(idOf(c)) ?? (film(c) ? 16 / 9 : 1) : 1 }
export const wide = t => shapeOf(t) > 1.3
/** Learns from a picture that has arrived. A square sleeve is only taken as a film when it clearly holds one; an upright picture with bars beside it fills the square. */
export const learn = (cover, img) => { const k = idOf(cover); if (shapes.has(k)) return; let r; try { r = shape(img, film(cover)) } catch { return } if (r < 1.3) r = film(cover) ? Math.max(1, r) : Math.abs(r - 1) < .015 ? 1 : Math.max(.5, r); shapes.set(k, +r.toFixed(3)); clearTimeout(learn.t); learn.t = setTimeout(() => localStorage.setItem('shapes3', JSON.stringify([...shapes].slice(-3000))), 2000) }
/** Pictures that are in memory already, with their own shape. */
export const drawn = new Map()
/** Fetches a cover before it is shown, but never holds the page for longer than `most`. */
export const bring = (t, size, most = 450) => { const u = art(t?.cover, size); if (!u || drawn.has(u)) return Promise.resolve(); return Promise.race([image(u).then(async i => { await i.decode?.().catch(() => {}); learn(t.cover, i); drawn.set(u, i.naturalWidth / i.naturalHeight) }).catch(() => {}), new Promise(f => setTimeout(f, most))]) }
// Lyric uploads share the same busy thumbnails, so they get a drawn sleeve instead.
export const redrawn = t => ui.redraw && !!t?.video && /動態歌詞|动态歌词|歌詞|歌词|lyric|pinyin|高音質|無損|翻唱|cover/i.test(t.title ?? '')
export { invoke }
/** The shape of the official player for the current song: a song from an album is a square picture, so its frame is square too and no black is left beside it. */
export const frame = () => { const x = s.now.track?.stand_in ?? s.now.track; return x && !x.video ? 1 : 16 / 9 }
/** A press shows at once; what the player answers a moment later only confirms it. */
let said = 0, want = null; export const toggle = () => { const n = s.now.time; if (s.now.track) { said = performance.now() + 1200; want = !n.playing; base = clock(); at = performance.now(); s.now.time = { ...n, playing: !n.playing, waiting: false } } return api('toggle') }
export const skip = by => api('skip', { by })
/** The level of sound. It stands on screen for a moment after every change, whoever made it. */
let volT; export const loud = () => s.vol ?? s.now.volume, volume = v => { s.vol = Math.max(0, Math.min(1, Math.round(v * 100) / 100)); save({ volume: s.vol }); clearTimeout(volT); volT = setTimeout(() => s.vol = null, 900) }
/** Muting remembers the level it came from. */
export const mute = () => { const v = loud(); if (v) look({ level: v }); volume(v ? 0 : ui.level || .5) }, sound = v => v ? `${t('volume')} ${Math.round(v * 100)}` : t('silent')

// The clock runs here between reports, so progress is smooth without polling.
let base = 0, at = 0
export const clock = () => { const n = s.now.time; return n.playing && !n.waiting ? Math.min(n.dur || 1e12, base + (performance.now() - at) * (s.now.embed ? 1 : s.now.speed)) : base }
// After a seek the clock starts from the new place at once; late reports from the old place are ignored for a moment.
let aim = -1, until = 0
export const seek = ms => { ms = Math.max(0, Math.round(ms)); aim = base = ms; at = performance.now(); until = at + 2500; s.now.time = { ...s.now.time, pos: ms }; return api('seek', { ms }) }
const tick = n => { const now = performance.now(); if (want !== null) { if (now > said || n.playing === want) want = null; else n = { ...n, playing: want } } if (aim >= 0 && now < until && Math.abs(n.pos - aim - (now - until + 2500)) > 1800) n = { ...n, pos: Math.round(clock()) }; else aim = -1; base = n.pos; at = now; s.now.time = n; anchor() }
// When the current song began, in clock time. It moves only when it is clearly wrong, so the times on screen stay calm.
const anchor = () => { const b = Date.now() - clock() / (s.now.speed || 1); if (Math.abs(b - s.start) > 1500) s.start = b }
setInterval(anchor, 15000)
export const span = e => (e.ms || e.dur * 1000 || 0) / (s.now.speed || 1)
/** Clock time at which each song in the queue starts; the last entry is when everything has been played. */
export function hours(from, list) { const o = [from]; for (const e of list) o.push(o.at(-1) + span(e)); return o }
/** Roughly how wide a heading runs, in its own font size; the style uses it to keep the heading on one line. */
export const ems = x => Math.max(1, [...x].reduce((n, c) => n + (c === ' ' ? .28 : c > '\u2e7f' ? 1.02 : /[A-ZmwMW]/.test(c) ? .8 : .56), 0)).toFixed(2)
export const hm = ms => { const d = new Date(ms); return String(d.getHours()).padStart(2, '0') + ':' + String(d.getMinutes()).padStart(2, '0') }
/** A clock time that may lie on another day. */
export const till = ms => { const d = ms - Date.now(); if (d < 12 * 36e5) return hm(ms); const a = new Date(), b = new Date(ms), n = Math.round((new Date(b.getFullYear(), b.getMonth(), b.getDate()) - new Date(a.getFullYear(), a.getMonth(), a.getDate())) / 864e5); return !n ? hm(ms) : `${n === 1 ? new Intl.RelativeTimeFormat(ui.lang, { numeric: 'auto' }).format(1, 'day') : new Intl.DateTimeFormat(ui.lang, n < 7 ? { weekday: 'short' } : { month: 'numeric', day: 'numeric' }).format(b)} ${hm(ms)}` }
export const long = ms => { const m = Math.round(ms / 6e4), h = m / 60 | 0; return h ? m % 60 ? t('dur_h', h, m % 60) : t('dur_h0', h) : t('minutes', m) }
function state(n) {
  const old = s.now.track?.id; if ((n.marks ?? 0) > (s.now.marks ?? 0)) turned = Date.now(); s.now = n; tick(n.time); if (n.rev !== s.q.rev || n.at !== s.q.at || n.medley !== s.q.medley) pull(n); if (n.track?.id !== old) changed(n.track)
  if (n.embed && !embedded && (n.error === 'cut' || n.direct_off)) { const k = String(n.direct_off ?? ''); if (!k || localStorage.off !== k) toast(k ? t('direct_off', hm(n.direct_off)) : t('official_now')); localStorage.off = k; embedded = true }
  const er = n.error ?? (n.time.away ? 'offline' : null); if (er !== err) { err = er; if (er === 'offline') api('local').catch(() => []).then(l => { const dl = savedTracks(), act = l.length > 2 ? { label: t('local_go'), run: () => play(l, 0, false, null, { k: 'local' }) } : dl.length ? { label: t('dl_play_saved'), run: () => play(dl, 0, false, false, { k: 'dl' }) } : null; toast(t('away'), act) }); if (er === 'file') toast(t('file_gone')); if (er === 'window') toast(t('no_window')); if (er === 'output') toast(t('no_output')) }
}
let err = null, embedded = false, pulling = 0, turned = 0
// One history for everything that can be taken back. The queue keeps its own; whichever changed last goes first.
const acts = []
export function record(text, run, tag) { const a = { at: Date.now(), text, run, tag }; acts.push(a); if (acts.length > 30) acts.shift(); return a }
export function undoable(text, run, tag) { const a = record(text, run, tag); toast(text, { label: t('undo'), run: () => { const i = acts.indexOf(a); if (i >= 0) acts.splice(i, 1); run() } }) }
async function pull(n) { const k = ++pulling, q = await api('queue'); if (k === pulling) s.q = { ...q, medley: n.medley } }
// The look follows the song. Colour and score arrive a moment after the song, so the choice waits for them, once per song.
let due; export const recast = (wait = 0) => { clearTimeout(due); if (ui.theme !== 'auto') { s.world = ui.theme; return } due = setTimeout(() => { if (s.hold || !s.now.track) return; s.world = localStorage.world = cast({ id: s.now.track.id, pig: s.pig, score: s.score }, s.world, THEMES) }, wait) }
async function changed(tr) {
  aim = -1; s.lyrics = null; s.pig = null; s.score = null; if (!tr) return; recast(900); const id = tr.id; api('score', { id }).then(x => { if (x && s.now.track?.id === id) s.score = x }).catch(() => {})
  pigments(art(tr.cover, 180)).then(p => { if (s.now.track?.id === id) s.pig = p })
  again()
}
export async function again() { const tr = s.now.track, id = tr?.id; if (!id) return; try { const l = await api('lyrics', { track: tr }); if (s.now.track?.id === id) s.lyrics = l } catch { if (s.now.track?.id === id) s.lyrics = { lines: [], synced: false, none: true } } }
export function toast(text, act) { const id = Math.random(); s.toast = { id, text, act }; setTimeout(() => { if (s.toast?.id === id) s.toast = null }, act ? 7000 : 2600) }
export function explain(e) { const k = String(e?.message ?? e); if (k === 'busy') return t('busy_s'); return ['offline', 'unplayable', 'signed_out', 'format', 'link', 'empty', 'importing', 'no_sound', 'no_folder', 'no_device', 'denied', 'full', 'renew_failed'].includes(k) ? t(k) : t('failed') }
export const attempt = async (p, ok) => { try { const r = await p; if (ok) toast(ok); return r } catch (e) { toast(explain(e)) } }
/** Songs kept on this device, to be heard without a connection. The player reports its progress as events. */
export const DL_MAX = 900
export const dlOk = x => !(x?.dur > DL_MAX)
export const download = (tracks, quality) => { const all = Array.isArray(tracks) ? tracks : [tracks], l = all.filter(dlOk); if (!l.length) { if (all.length) toast(t('dl_too_long')); return Promise.resolve() } return attempt(api('download', { tracks: $state.snapshot(l), ...(quality ? { quality } : {}) }), t('dl_added', l.length)) }
export const cancelDownload = ids => attempt(api('download_cancel', { ids }))
export const removeDownload = id => attempt(api('download_remove', { id }))
/** A saved song as a track the player accepts: both the wire names and the shown ones. */
export const asTrack = k => ({ id: k.id, title: k.name, artist: k.by, name: k.name, by: k.by, cover: '', dur: k.dur, video: false })
export const savedTracks = () => (s.downloads?.saved ?? []).map(asTrack)
function putDownloads(v) { const saved = v?.saved ?? [], done = v?.done ?? []; s.downloads = { jobs: v?.jobs ?? [], done, saved, bytes: v?.bytes ?? 0 }; s.savedIds = new Set([...saved.map(k => k.id), ...done]) }
export const clearDownloads = async () => { const v = await attempt(api('download_clear'), t('dl_cleared')); if (v) putDownloads(v); return v }

let saving
export function save(patch) { Object.assign(s.set, patch); clearTimeout(saving); const send = () => api('set', patch); 'eq' in patch || 'volume' in patch || 'speed' in patch ? send() : (saving = setTimeout(send, 60)) }
let uiSave
export function look(patch) { Object.assign(ui, patch); if (patch.theme) recast(); clearTimeout(uiSave); uiSave = setTimeout(() => api('set', { ui: $state.snapshot(ui) }), 120) }

// Every page keeps the place it was scrolled to, for the way back and for the four main places.
const spots = {}, boxes = () => [...document.querySelectorAll('main .in .scroll, main .in > *')].filter(e => e.scrollHeight > e.clientHeight + 1 || e.scrollTop)
const leave = () => { const o = boxes().map(e => e.scrollTop); if (s.page.key) spots[s.page.key] = o; spots[s.page.name] = o }
const land = k => { const want = spots[k]; if (!want?.some(Boolean)) return; const page = s.page, t0 = performance.now(); let stop = false; const off = () => stop = true; addEventListener('wheel', off, { once: true, passive: true }); addEventListener('pointerdown', off, { once: true }); const f = () => { if (stop || s.page !== page || performance.now() - t0 > 2500) return; const b = boxes(); let ok = b.length >= want.length; want.forEach((v, i) => { if (b[i] && v && Math.abs(b[i].scrollTop - v) > 2) { b[i].scrollTop = v; if (Math.abs(b[i].scrollTop - v) > 2) ok = false } }); if (!ok || performance.now() - t0 < 200) requestAnimationFrame(f) }; requestAnimationFrame(f) }
export const top = () => boxes().forEach(e => e.scrollTo({ top: 0, behavior: 'smooth' }))
const ROOTS = ['today', 'library', 'lists', 'stats']
export function go(name, args = {}) { if (s.page.name === name && JSON.stringify(args) === JSON.stringify(s.page.args ?? {})) { if (s.full) s.full = false; else if (ROOTS.includes(name)) top(); return } leave(); const a = ROOTS.indexOf(s.page.name), b = ROOTS.indexOf(name); s.dir = b < 0 ? 1 : a < 0 ? -1 : Math.sign(b - a); if (b >= 0) setTimeout(() => land(name)); const root = b >= 0; if (s.page.name === 'find' && name !== 'find') { s.page.args = { ...s.page.args, q: s.typed }; s.typed = '' } s.back = root ? [] : [...s.back, s.page].slice(-20); s.page = { name, args, key: Math.random() }; s.full = false }
export function back() { if (s.back.length) { if (s.page.name === 'find') s.typed = ''; leave(); s.dir = -1; s.page = s.back.at(-1); s.back = s.back.slice(0, -1); land(s.page.key ?? s.page.name) } else if (s.full) s.full = false }

/** Where the pigment should start spreading from, in window fractions. */
export const press = { x: .25, y: .5, t: 0 }
addEventListener('pointerdown', e => { press.x = e.clientX / innerWidth; press.y = e.clientY / innerHeight; press.t = performance.now() }, true)
// Songs that were lined up by hand, or an end that was planned, do not vanish without a word.
const over = async p => { const n = s.q.list.slice(s.q.at + 1).filter(x => x.asked === 1).length, end = s.now.until, r = await attempt(p()); if (r !== undefined && (n || end)) toast(end ? t('until_gone', hm(end)) : t('q_gone', n), { label: t('undo'), run: undo }); return r }
/** Sharing between devices: `on`, `cancel`, `now`, `off`, `take`, `pass`. */
export const cloud = async (what, x = {}) => { const v = await attempt(api('cloud', { do: what, lang: ui.lang, ...x })); if (v) s.cloud = v; return v }
/** `own`: whether this is a list of the person's, which may have songs from outside woven in. Left out, the player sees from the songs. */
export const play = (tracks, at = 0, shuffle = false, own, from = null) => over(() => api('play', { tracks: $state.snapshot(tracks), at, shuffle, own, from: $state.snapshot(from) })), radio = track => over(() => api('radio', { track }))
/** Not to be offered again: this song, or everything by its singer. What the person has saved stays theirs. */
async function shun(track, singer, x) { const mark = await attempt(api('block', { track, singer })); if (mark === undefined) return; x.gone?.(); if (s.page.name !== 'today') s.homeRev++; undoable(singer ? t('blocked_by', track.by) : t('blocked', track.name), async () => { await api('block', { track, singer, on: false }); if (mark && s.now.marks === mark) await api('undo'); x.back?.(); s.homeRev++ }) }
const less = (track, x) => { const by = track.by && { label: t('songs_by', track.by), run: () => shun(track, true, x) }; if (s.liked.has(track.id)) return by && { label: t('less_by', track.by), run: by.run }; const one = { label: t('this_song'), run: () => shun(track, false, x) }; return { label: t('dislike'), ...(by ? { sub: [one, by] } : { run: one.run }) } }
export async function like(track, on) { on ??= !s.liked.has(track.id); const n = new Set(s.liked); on ? n.add(track.id) : n.delete(track.id); s.liked = n; if (s.now.track?.id === track.id) s.now.liked = on; const one = $state.snapshot(track), tag = 'like ' + track.id; for (let i = acts.length; i--;) if (acts[i].tag === tag) acts.splice(i, 1); const was = await attempt(api('like', { track: one, on }))
  if (!on && was) undoable(t('unliked', track.name ?? track.title), async () => { const m = new Set(s.liked); m.add(one.id); s.liked = m; if (s.now.track?.id === one.id) s.now.liked = true; await attempt(api('like', { track: one, on: true, was })) }, tag) }
/** The favourites are a playlist of the person's; which one, they decide. */
export const loadBest = async () => { const b = await api('best').catch(() => null); if (b) s.best = { id: b.id, auto: b.auto, ids: new Set(b.ids) } }
export const star = async (track, on) => { on ??= !s.best.ids.has(track.id); const one = $state.snapshot(track), put = v => { const n = new Set(s.best.ids); v ? n.add(one.id) : n.delete(one.id); s.best = { ...s.best, ids: n }; return attempt(api('favour', { track: one, on: v, name: t('best') })) }; if (await put(on) === undefined) return loadBest(); undoable(t(on ? 'best_in' : 'best_out', one.name ?? one.title), () => put(!on)) }
export const undo = async () => { if (acts.length && acts.at(-1).at >= turned) { const a = acts.pop(); await a.run(); return toast(t('undone_of', a.text)) } if (await api('undo')) toast(t('undone_q')) }
export const setAside = async (l, say = true) => { const have = new Set(l.map(x => x.id)); await api('set_aside', { tracks: [...$state.snapshot(l), ...$state.snapshot(s.aside).filter(x => !have.has(x.id))].slice(0, 200) }); if (say) undoable(t('aside_ok'), () => dropAside(l.map(x => x.id))) }
export const dropAside = ids => api('set_aside', { tracks: $state.snapshot(s.aside).filter(x => !ids.includes(x.id)) })
export const next = (l, how = {}) => attempt(api('enqueue', { tracks: $state.snapshot(l), next: true, ...how })).then(() => toast(t('queued'), { label: t('undo'), run: undo }))
export const refreshLists = async () => { s.lists = await api('playlists') }
export function newList(tracks = []) { s.ask = { title: t('ls_new'), value: '', ok: t('create'), done: async name => { const id = await api('new_playlist', { name, tracks: $state.snapshot(tracks) }); await refreshLists(); if (tracks.length) toast(t('added_to', name)); else go('list', { id, name }) } } }
/** Exports come in several encodings: Apple Music writes UTF-16, older players the system's own. */
const decode = b => { const u = new Uint8Array(b); if (u[0] === 0xff && u[1] === 0xfe) return new TextDecoder('utf-16le').decode(b); if (u[0] === 0xfe && u[1] === 0xff) return new TextDecoder('utf-16be').decode(b); for (const e of ['utf-8', 'big5', 'gb18030', 'shift_jis']) try { return new TextDecoder(e, { fatal: true }).decode(b) } catch {} return new TextDecoder().decode(b) }
const own = new Set()
/** A file that was dropped on the window. The program hands it over in pieces, so it behaves like one that was chosen here, at any size. */
const far = (i, name, end, from = 0) => { const size = end - from, MB = 4 << 20, f = { name, size, slice: (a = 0, b = size) => far(i, name, from + Math.min(size, Math.max(0, b)), from + Math.min(size, Math.max(0, a))), arrayBuffer: async () => { const o = new Uint8Array(size); for (let p = 0; p < size; p += MB) o.set(new Uint8Array(await invoke('piece', { i, from: from + p, to: from + Math.min(size, p + MB) })), p); return o.buffer }, text: async () => new TextDecoder().decode(await f.arrayBuffer()), stream: () => { let p = 0; return new ReadableStream({ async pull(c) { if (p >= size) return c.close(); const b = new Uint8Array(await invoke('piece', { i, from: from + p, to: from + Math.min(size, p + MB) })); if (!b.length) return c.close(); p += b.length; c.enqueue(b) } }) } }; return f }
export const copy = async x => { try { await navigator.clipboard.writeText(x); toast(t('copied')) } catch { toast(t('failed')) } }
export async function importFile(f) {
  // What Google exports is read here, so that an archive of any size is never loaded as a whole.
  let pack = null; if (/\.(zip|html?|json|csv)$/i.test(f.name)) try { if (/\.zip$/i.test(f.name)) { s.job = { n: 0, of: 0, resting: null, row: [], all: [], t0: Date.now() }; go('import') } const { takeout } = await import('./takeout.js'); pack = await takeout(f) } catch { pack = /\.zip$/i.test(f.name) ? { empty: true } : null }
  if (pack?.empty) { s.job = null; return toast(t('im_empty')) }
  if (pack) { s.job = { n: 0, of: 0, resting: null, row: [], all: [], t0: Date.now() }; go('import'); try { const r = await api('import_takeout', { pack }); await refreshLists(); s.job = { done: { ...r, silent: /\.zip$/i.test(f.name) && !pack.plays.length && !pack.other.length }, all: s.job?.all ?? [] }; s.homeRev++ } catch (e) { s.job = null; toast(explain(e)) } return }
  if (/\.html?$/i.test(f.name)) { const { read } = await import('./tape.svelte.js'), got = read(await f.text()); if (!got) return toast(t('tp_bad')); return go('tape', { got }) }
  s.job = { n: 0, of: 0, resting: null, row: [], all: [], t0: Date.now() }; go('import')
  try { const r = await api('import_file', { name: f.name, text: decode(await f.arrayBuffer()) }); await refreshLists(); s.job = { done: r, all: s.job?.all ?? [] }; s.homeRev++ } catch (e) { s.job = null; toast(explain(e)) }
}
export async function openTrackMenu(e, track, extra = {}) {
  e.preventDefault(); e.stopPropagation(); const r = e.currentTarget.getBoundingClientRect(), pt = e.type === 'contextmenu' && e.clientX, [cx, cy] = [e.clientX, e.clientY]; const plain = $state.snapshot(track)
  // A song that is only a file has no page on YouTube.
  const here = track.id.startsWith('~'), path = s.disk?.able ? await api('file_of', { id: track.id }).catch(() => null) : null
  // Every playlist is offered, and the ones that hold the song already say so.
  const have = new Set(s.lists.length ? await api('lists_of', { id: track.id }).catch(() => []) : []), file = l => { const on = have.has(l.id), put = () => api('add_to', { id: l.id, tracks: [plain] }).then(refreshLists), out = () => api('remove_from', { id: l.id, track: plain.id }).then(refreshLists); return { label: l.name, on, run: async () => { if (await attempt((on ? out : put)().then(() => 1))) undoable(t(on ? 'out_of' : 'added_to', l.name), on ? put : out) } } }
  const dl = (() => { if (here) return null; const j = s.downloads.jobs.find(x => x.id === track.id), done = s.downloads.done.includes(track.id); if (j && ['queued', 'working', 'waiting'].includes(j.state)) return { label: t('dl_cancel'), run: () => cancelDownload([track.id]) }; if (!dlOk(track)) return null; if (j && j.state === 'failed') return { label: t('dl_retry'), run: () => download([plain]) }; if (done) return { label: t('dl_remove'), run: () => removeDownload(track.id) }; return { label: t('dl_save'), run: () => download([plain]) } })()
  s.menu = { id: track.id, x: pt ? cx : r.right, y: pt ? cy : r.bottom + 4, top: pt ? undefined : r.top, right: !pt, items: [
    { label: t('play_next'), run: () => attempt(api('enqueue', { tracks: [plain], next: true }), t('queued')) }, { label: t('play_last'), run: () => attempt(api('enqueue', { tracks: [plain] }), t('queued')) }, { label: t('to_aside'), run: () => setAside([plain]) }, { label: t('radio'), run: () => radio(plain) }, null,
    { label: s.liked.has(track.id) ? t('unlike') : t('like'), run: () => like(plain) }, { label: t(s.best.ids.has(track.id) ? 'best_off' : 'best_on'), run: () => star(plain) },
    { label: t('add_to'), sub: [{ label: t('new_list'), run: () => newList([plain]) }, ...(s.lists.length ? [null] : []), ...s.lists.map(file)] }, null,
    ...(track.id === s.now.track?.id ? [s.lyrics?.synced && { label: t('dr'), run: drill }, !mobile && { label: t('wd'), on: s.words, run: () => invoke('words', { on: !s.words }).catch(() => {}) }] : []),
    { label: t('song_page'), run: () => go('song', { track: plain }) },
    track.artistId && { label: t('go_artist'), run: () => go('open', { id: track.artistId, kind: 'artist' }) }, track.albumId && { label: t('go_album'), run: () => go('open', { id: track.albumId, kind: 'album' }) },
    less(plain, extra),
    ...(dl ? [dl] : []),
    path && { label: t('fl_show'), run: () => attempt(api('show_file', { id: track.id })) },
    ...(here ? [] : [{ label: t('open_yt'), run: () => invoke('open', { url: `https://www.youtube.com/watch?v=${track.id}` }).catch(() => toast(t('failed'))) }, { label: t('copy_link'), run: () => { own.add(track.id); copy(`https://music.youtube.com/watch?v=${track.id}`) } }]),
    extra.remove && { label: t('remove'), run: extra.remove },
  ].filter(x => x !== undefined && x !== false && x !== '').filter((x, i, a) => x || (a[i + 1] && i)) }
}
/** Live analysis frames, only while something on screen uses them. */
export function watch(fn) { const c = new Channel(); c.onmessage = fn; invoke('look', { to: c, on: true }); return () => { c.onmessage = () => {}; invoke('look', { to: new Channel(), on: false }) } }
/** Stay on the line being sung. */
export function drill() { const l = (s.lyrics?.synced ? s.lyrics.lines : []).filter(x => x.text); if (!l.length) return toast(t('dr_none')); const p = clock() + 200, i = Math.max(0, l.findLastIndex(x => x.at <= p)); s.full = true; s.drill = { i, n: 1 } }
export const mobile = /Android|iPhone|iPad/.test(navigator.userAgent)
// Words that name the device are others on a phone.
if (mobile) for (const w of Object.values(tables)) for (const k in w) if (k.endsWith('_m')) w[k.slice(0, -2)] = w[k]
// A finger does not hover, and a phone leaves the last thing touched in that state. What hovering shows on a computer is shown while pressing instead.
if (mobile) { const seen = new WeakSet(), turn = l => { for (const r of l) { if (r.selectorText?.includes(':hover')) r.selectorText = r.selectorText.replaceAll(':hover', ':active'); if (r.cssRules?.length) turn(r.cssRules) } }, all = () => { for (const h of document.styleSheets) if (!seen.has(h)) try { turn(h.cssRules); seen.add(h) } catch { /* not read yet */ } }; all(); document.addEventListener('load', all, true) }
export async function boot() {
  if (window.Shell) {
    window.__edges = () => String(window.Shell.getEdges()).split(' ').forEach((x, i) => document.documentElement.style.setProperty('--s' + 'trbl'[i], x + 'px')); window.__edges()
    window.__back = () => { if (s.menu) s.menu = null; else if (document.querySelector('dialog[open]')) document.querySelector('dialog[open]').close(); else if (s.drill) s.drill = null; else if (s.sheet) s.sheet = false; else if (s.full) s.full = false; else if (s.back.length) back(); else if (s.page.name !== 'today') go('today'); else return false; return true }
  }
  if (!mobile) invoke('words', {}).then(v => s.words = v).catch(() => {}); listen('words', e => s.words = e.payload.on); listen('away', e => away(e.payload)); listen('shrunk', () => toast(t('mini_yt')))
  s.set = await api('settings'); Object.assign(ui, UI, s.set.ui); if (!s.set.ui?.cast) look({ cast: 1, theme: 'auto' }); if (s.set.ui && !s.set.ui.sky && s.set.ui.snow === false) ui.sky = 'off'; if (!THEMES.includes(ui.theme)) ui.theme = 'auto'; s.world = ui.theme !== 'auto' ? ui.theme : THEMES.includes(localStorage.world) ? localStorage.world : 'field'; if (!s.set.ui?.lang) look({ lang: ui.lang })
  s.liked = new Set(await api('liked_ids')); refreshLists(); loadBest(); state(await api('state')); api('aside').then(x => s.aside = x); listen('aside', e => s.aside = e.payload); listen('preview', e => s.hearing = e.payload); listen('passed', e => toast(t(e.payload.why === 'file' ? 'passed_file' : 'passed', e.payload.name)));
  api('folders').then(v => s.disk = v).catch(() => {}); listen('folders', e => s.disk = e.payload); listen('found', e => { s.found = e.payload; if (e.payload.asked && !e.payload.allowed) toast(t('fl_no')) })
  api('downloads').then(putDownloads).catch(() => {})
  listen('download', e => { const was = new Map((s.downloads?.jobs ?? []).map(j => [j.id, j.state])), next = e.payload, jobs = next.jobs ?? []; putDownloads(next); for (const j of jobs) { const had = was.get(j.id); if (j.state === 'done' && had && had !== 'done') toast(t('dl_done', j.name)); else if (j.state === 'failed' && had && had !== 'failed') toast(t('dl_failed', j.name)) } })
  listen('opened', e => { const { error, folder, n } = e.payload; if (error) toast(explain(error)); else if (folder && !mobile) toast(t('fl_open', n), { label: t('fl_keep'), run: async () => { s.disk = await api('add_folder', { path: folder }); go('files') } }) })
  api('renewal').then(v => { s.renew = v; if (v.was) toast(t('rn_done', v.now)) }).catch(() => {}); listen('renew', e => s.renew = e.payload)
  if (!mobile) { listen('drag', e => s.drag = { ...s.drag, ...e.payload, at: performance.now() })
    listen('dropped', e => { const l = e.payload.map((f, i) => far(i, f.name, f.size)); if (s.page.name === 'sync' && /\.(lrc|txt)$/i.test(l[0].name)) dispatchEvent(new CustomEvent('words-file', { detail: l[0] })); else importFile(l[0]) }) }
   listen('local', () => toast(t('local_now')))
  listen('restored', e => toast(!e.payload?.lasting ? t('no_saving') : e.payload.from ? t('restored', new Intl.DateTimeFormat(ui.lang, { month: 'long', day: 'numeric', hour: 'numeric', minute: '2-digit' }).format(e.payload.from)) : t('restored_new'))); listen('state', e => state(e.payload)); listen('pos', e => tick(e.payload)); listen('score', e => { if (e.payload && e.payload.id === s.now.track?.id) s.score = e.payload })
  listen('library', async () => { s.liked = new Set(await api('liked_ids')); refreshLists(); loadBest(); s.libRev++ })
  listen('grown', () => { if (s.page.name !== 'today') s.homeRev++ })
  // Songs arrive faster than a picture is worth drawing, so only the last few are kept for the screen.
  listen('import', e => { const j = s.job, p = e.payload; if (!j || j.done) return; const x = p.track; if (x && j.all?.length < 1000 && !j.all.some(y => y.id === x.id)) j.all.push(x); s.job = { ...j, n: p.n ?? j.n, of: p.of ?? j.of, resting: p.resting, row: x && !j.row.some(y => y.id === x.id) ? [...j.row, x].slice(-9) : j.row } })
  // An address copied inside this window is meant for somebody else.
  const took = l => { for (const x of l) if (own.has(x.id)) api('copied_drop', { id: x.id }); s.copied = l.filter(x => !own.has(x.id)) }; if (!mobile) { api('copied').then(took).catch(() => {}); listen('copied', e => took(e.payload)) }
  listen('account', async e => { s.account = e.payload; s.set = { ...s.set, ...await api('settings') }; if (e.payload.error) toast(explain(e.payload.error)); else if (e.payload.synced) toast(t('im_done', e.payload.synced.liked)) })
  api('cloud').then(v => s.cloud = v).catch(() => {}); listen('cloud', e => s.cloud = e.payload); listen('settings', async () => { s.set = { ...s.set, ...await api('settings') }; loadBest() }); listen('handed', e => toast(t('cl_handed', e.payload.name)))
  matchMedia('(prefers-color-scheme: dark)').addEventListener('change', e => s.sysDark = e.matches)
  const size = () => { s.narrow = innerWidth < 760; s.tall = s.narrow || innerHeight > innerWidth * 1.15; s.u = s.tall ? 1 : Math.max(1, Math.min(1.4, innerWidth / 1280, innerHeight / 820)); s.mini = !mobile && innerWidth < 480 && innerHeight < 500 }; addEventListener('resize', size); size()
}
export const mmss = ms => { const n = Math.max(0, Math.floor(ms / 1000)), h = n / 3600 | 0, m = (n % 3600) / 60 | 0; return (h ? h + ':' + String(m).padStart(2, '0') : m) + ':' + String(n % 60).padStart(2, '0') }
export const sleepMenu = e => { const r = e.currentTarget.getBoundingClientRect(), set = v => attempt(api('sleep', { v })), n = s.now.sleep; s.menu = { x: r.right, y: r.bottom + 4, top: r.top, right: true, items: [...(typeof n === 'number' ? [{ label: t('sleep_left', Math.max(1, Math.round((n - Date.now()) / 6e4))), on: true, run: () => {} }, null] : []), ...[15, 30, 45, 60, 90].map(m => ({ label: t('sleep_min', m), run: () => set(m) })), { label: t('sleep_track'), run: () => set('track'), on: n === 'track' }, ...(n ? [null, { label: t('off'), run: () => set(null) }] : [])] } }

if (import.meta.env.DEV || import.meta.env.VITE_ST) window.__st = { s, ui, look, go, api, t, seek, play, wide }
