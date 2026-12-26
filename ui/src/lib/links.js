// Addresses from YouTube: a list opens as a playlist, songs are handed back to choose from.
import { api, s, t, toast, explain, refreshLists, go } from './store.svelte.js'
export const isLink = x => /https?:\/\/\S*(youtu\.be\/|youtube\.com\/)\S+/.test(x)
export async function useLinks(url) { try { const r = await api('import_link', { url }); if (r.lists.length) { await refreshLists(); toast(t('im_done', r.lists.reduce((a, l) => a + l.added, 0))) } if (r.lists.length && !r.songs.length) { const l = r.lists[0]; r.lists.length === 1 ? go('list', { id: l.id, name: l.name }) : go('lists'); return null } return r } catch (e) { toast(explain(e)) } }
