// One colour per song, taken from its cover, loaded a few at a time and shared by every page that draws many songs.
import { SvelteMap } from 'svelte/reactivity'; import { art } from './store.svelte.js'; import { pigments } from './tint.js'
export const hues = new SvelteMap(); let wait = [], run = 0
const pick = p => [...p].sort((a, b) => Math.hypot(b[1], b[2]) - Math.hypot(a[1], a[2]))[0]
async function work() { run++; while (wait.length) { const x = wait.shift(); if (hues.has(x.id)) continue; try { const p = await pigments(art(x.cover, 60)); hues.set(x.id, p ? pick(p) : [.5, 0, 0]) } catch { hues.set(x.id, [.5, 0, 0]) } } run-- }
export function want(tracks) { const have = new Set(wait.map(x => x.id)); for (const x of tracks) if (x?.cover && !hues.has(x.id) && !have.has(x.id)) wait.push(x); while (run < 5 && wait.length) work() }
/** A colour that stays readable as a mark on either ground. */
export const ink = (id, dark, L) => { const c = hues.get(id); if (!c) return 'var(--g3)'; const k = Math.min(1.6, Math.max(1, .1 / (Math.hypot(c[1], c[2]) + 1e-4))) * (Math.hypot(c[1], c[2]) < .02 ? 0 : 1) || 1; return `oklab(${L ?? (dark ? Math.max(.62, Math.min(.84, c[0] + .15)) : Math.max(.46, Math.min(.64, c[0])))} ${(c[1] * k).toFixed(3)} ${(c[2] * k).toFixed(3)})` }
export const wheel = id => { const c = hues.get(id); return !c || Math.hypot(c[1], c[2]) < .03 ? 20 + (c?.[0] ?? 0) : (Math.atan2(c[2], c[1]) * 180 / Math.PI + 380) % 360 / 20 }
