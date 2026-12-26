// What a hand can do with any song: hold to hear its refrain, flick with the right button, open its menu.
import { s, api, openTrackMenu, setAside, like, next, attempt, toast, t, undo } from './store.svelte.js'
let muted = 0
export const quiet = () => performance.now() < muted
export const direct = () => !s.now.embed && !s.set?.official
const DO = {
  up: x => next([x]), down: x => setAside([x]), left: x => like(x, !s.liked.has(x.id)),
  right: x => attempt(api('enqueue', { tracks: [$snap(x)] })).then(() => toast(t('queued'), { label: t('undo'), run: undo })),
}
const $snap = x => JSON.parse(JSON.stringify(x))
export const song = (track, extra = {}) => el => {
  let timer, held = false, x0, y0
  const off = () => { clearTimeout(timer); removeEventListener('pointermove', far); removeEventListener('pointerup', up, true); removeEventListener('pointercancel', up, true) }
  const far = e => { if (!held && Math.hypot(e.clientX - x0, e.clientY - y0) > 8) off() }
  const up = () => { off(); if (held) { held = false; muted = performance.now() + 260; s.held = null; api('preview') } }
  const flick = e => {
    const a = { x: e.clientX, y: e.clientY, track, dir: null }; let on = false
    const mv = q => { const dx = q.clientX - a.x, dy = q.clientY - a.y, d = Math.hypot(dx, dy); if (d > 12) on = true; if (on) s.flick = { ...a, d, dir: d < 34 ? null : Math.abs(dx) > Math.abs(dy) ? (dx > 0 ? 'right' : 'left') : dy > 0 ? 'down' : 'up' } }
    const menu = q => { if (on) { q.preventDefault(); q.stopImmediatePropagation() } removeEventListener('contextmenu', menu, true) }
    const fin = () => { removeEventListener('pointermove', mv); removeEventListener('pointerup', fin); removeEventListener('pointercancel', fin); const d = s.flick?.dir; s.flick = null; if (d) DO[d](track); setTimeout(() => removeEventListener('contextmenu', menu, true), 200) }
    addEventListener('pointermove', mv); addEventListener('pointerup', fin); addEventListener('pointercancel', fin); addEventListener('contextmenu', menu, true)
  }
  const down = e => { if (e.button === 2 && e.pointerType === 'mouse') return flick(e); if (e.button || !direct() || e.target.closest('[data-tool]')) return; x0 = e.clientX; y0 = e.clientY; timer = setTimeout(() => { held = true; s.held = { id: track.id }; api('preview', { track: $snap(track) }) }, 420); addEventListener('pointermove', far); addEventListener('pointerup', up, true); addEventListener('pointercancel', up, true) }
  const click = e => { if (quiet()) { e.preventDefault(); e.stopImmediatePropagation() } }
  const menu = e => { if (held) { e.preventDefault(); return } openTrackMenu(e, track, extra) }
  el.addEventListener('pointerdown', down); el.addEventListener('click', click, true); el.addEventListener('contextmenu', menu)
  return () => { off(); el.removeEventListener('pointerdown', down); el.removeEventListener('click', click, true); el.removeEventListener('contextmenu', menu) }
}
