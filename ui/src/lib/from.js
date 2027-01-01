// Where the songs of the queue come from: what the place is called, and the way back to it. And the one rule for a press on a song.
import { s, ui, t, go, play, radio, next, toggle, attempt, api, loadBest } from './store.svelte.js'
/** What a station is called. One made of singers carries their names. */
export const station = x => x.k === 'taste' ? x.artists.slice(0, 2).join(t('and')) : x.k === 'best' && x.name ? t('best') : t('sn_' + x.k)
const NAMES = { liked: () => t('library'), only: () => t('lib_only'), best: () => t('best'), files: f => f.name || t('files'), stats: () => t('recap'), aside: () => t('aside'), radio: f => t('src_radio', f.name ?? ''), find: f => t('src_find', f.name ?? ''), one: () => t('src_one'), made: () => t('make'), heard: () => t('src_heard'), import: () => t('src_import'), local: () => t('src_local'), vers: f => t('src_vers', f.name ?? ''), picked: () => t('src_picked'), station: f => f.name || t('sn_' + f.id) }
export const fromName = f => !f?.k ? '' : NAMES[f.k]?.(f) ?? f.name ?? ''
const WAYS = { liked: () => go('library'), only: () => go('library', { k: 'only' }), best: () => go('library', { k: 'best' }), files: () => go('files'), stats: () => go('stats'), station: () => go('today'), made: () => go('make'), list: f => go('list', { id: f.id, name: f.name }), open: f => go('open', { id: f.id, kind: f.kind }), find: f => go('find', { q: f.name }) }
export const fromGo = f => WAYS[f?.k] ? () => WAYS[f.k](f) : null
/** A press on a song in a list. The person decides what it means: the list from here on, this song and then ones like it, or this song next. A press on the song that is playing holds it or lets it go on. */
export const tap = (tracks, i, from = null, own) => {
  const x = tracks[i]; if (!x) return; if (x.id === s.now.track?.id && (!from || s.now.from?.k === from.k && (s.now.from?.id ?? null) === (from.id ?? null))) return toggle()
  if (ui.tap === 'one') return radio(x); if (ui.tap === 'next' && s.now.track) return next([x]); return play(tracks, i, false, own, from)
}
/** One song asked for by itself. Songs like it follow. */
export const alone = x => x.id === s.now.track?.id ? toggle() : ui.tap === 'next' && s.now.track ? next([x]) : radio(x)
/** The choice of the list that holds the favourites. */
export const bestMenu = (then = () => {}) => { const set = v => async () => { await attempt(api('set_best', v)); await loadBest(); then() }; return [...s.lists.map(l => ({ label: `${l.name}　${l.count}`, on: s.best.id === l.id, run: set({ id: l.id }) })), ...(s.lists.length ? [null] : []), { label: t('best_auto'), on: s.best.auto, run: set({}) }, { label: t('best_no'), on: !s.best.auto && s.best.id == null, run: set({ none: true }) }] }
/** Where songs come from that are played out of one of the person's lists. */
export const listFrom = l => l.id === s.best.id ? { k: 'best' } : { k: 'list', id: l.id, name: l.name }
/** A song's name without what was added in brackets or behind a dash, for the middle of a sentence. */
export const brief = n => (n?.length > 18 ? n.split(/\s*[(\[（【「〔]|\s[-–—|]\s/)[0].trim() : '') || (n ?? '')
export const left = () => Math.max(0, s.q.list.length - s.q.at - 1)
export const jump = key => attempt(api('jump', { key }))
