// The cover of a song that was pressed goes to the bar by itself, so the eye sees where the song went.
import { calm } from './spring.js'
let from = null
addEventListener('click', e => {
  const b = e.target.closest?.('button,[role=group]'), i = b?.querySelector?.('.pic img') ?? b?.closest?.('[role=group]')?.querySelector('.pic img'), r = i?.naturalWidth ? i.parentElement.getBoundingClientRect() : null
  from = r?.width && !b.closest('[data-band],.over') ? { src: i.currentSrc, r, t: performance.now() } : null
}, true)
/** `cover` is the address of the picture that now stands in the bar. */
export function land(cover) {
  const f = from; from = null; if (!f || !cover || calm() || performance.now() - f.t > 1600) return
  let same = false; try { same = decodeURIComponent(f.src).endsWith(cover) } catch {} if (!same) return
  requestAnimationFrame(() => {
    const to = document.querySelector('[data-fly]')?.getBoundingClientRect(); if (!to?.width) return
    const x = document.createElement('div'), y = document.createElement('div'), img = document.createElement('img'); img.src = f.src; img.alt = ''
    x.style.cssText = `position:fixed;z-index:59;left:${to.left}px;top:${to.top}px;width:${to.width}px;height:${to.height}px;pointer-events:none`; y.style.cssText = 'width:100%;height:100%;border-radius:7px;overflow:hidden;box-shadow:0 8px 24px rgb(0 0 0/.35)'; img.style.cssText = 'width:100%;height:100%;object-fit:cover'
    y.append(img); x.append(y); document.body.append(x)
    const dx = f.r.left + f.r.width / 2 - to.left - to.width / 2, dy = f.r.top + f.r.height / 2 - to.top - to.height / 2, k = Math.min(3, f.r.height / to.height), ms = 380 + Math.min(200, Math.hypot(dx, dy) * .2)
    // The two directions move on different curves, which bends the way.
    x.animate([{ transform: `translateX(${dx}px)` }, { transform: 'none' }], { duration: ms, easing: 'cubic-bezier(.3,.75,.3,1)' })
    y.animate([{ transform: `translateY(${dy}px) scale(${k})` }, { transform: 'none' }], { duration: ms, easing: 'cubic-bezier(.6,.05,.35,1)' }).finished.finally(() => x.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 120 }).finished.finally(() => x.remove()))
  })
}
