<script module>
  import { listen } from '@tauri-apps/api/event'
  /** How loud it is at the ear, 0 to 1, against the loudest moment so far. */
  export function ear() { const e = { v: 0, peak: .01 }; const u = listen('level', x => { e.peak = Math.max(e.peak * .995, x.payload, .004); e.v += (Math.min(1, x.payload / e.peak) - e.v) * .5 }); return { get v() { return e.v }, calm() { e.v *= .9; e.peak = .01 }, off() { u.then(f => f()) } } }
</script>
<script>
  // A ring that listens. While it does, trails grow around it as they do around the pole of the sky: longer with time, brighter with sound.
  import { calm } from '../lib/spring.js'
  let { on = false, size = 220, ear, onclick, label, children } = $props(); let cv = $state(), raf, amp = 0, T = 0, last = 0, grown = .16
  const N = 15, h = i => { const v = Math.sin(i * 91.7 + 3.1) * 43758.5; return v - Math.floor(v) }
  function draw(now) {
    if (!cv) return; const d = Math.min(2, devicePixelRatio), S = size * 2.1, px = Math.round(S * d); if (cv.width !== px) cv.width = cv.height = px; const g = cv.getContext('2d'), css = getComputedStyle(cv), hot = css.getPropertyValue('--hot'), inkc = css.getPropertyValue('--ink'), dt = Math.min(50, now - last), s = dt / 1000; last = now
    amp += ((on ? ear.v : 0) - amp) * (1 - Math.exp(-dt / 90)); grown += ((on ? 1 : .16) - grown) * (1 - Math.exp(-s * (on ? .16 : 2.4))); if (!calm()) T += s * (on ? .05 + amp * .5 : 0)
    g.setTransform(d, 0, 0, d, 0, 0); g.clearRect(0, 0, S, S); const c = S / 2, R = size / 2; g.lineWidth = 1.5; g.strokeStyle = on ? hot : inkc; g.beginPath(); g.arc(c, c, R - 1 + amp * 5, 0, 7); g.stroke(); g.strokeStyle = hot
    for (let i = 0; i < N; i++) { const r = R + 12 + i * (size * .034) + h(i) * 4, a = h(i + .4) * 6.283 + T * (1.1 - i * .02), l = (.25 + h(i + .8) * 1.5) * grown * 2.1, k = Math.max(0, Math.min(1, amp * 1.7 - i / N * .8)); g.lineWidth = 1.2 + h(i + .2) * .9; for (let j = 0; j < 10; j++) { g.globalAlpha = (j + 1) / 10 * (on ? .3 + k * .7 : .4) * (1 - i / N * .55); g.beginPath(); g.arc(c, c, r, a + l * j / 10, a + l * (j + 1.06) / 10); g.stroke() } } g.globalAlpha = 1
    if (on || amp > .01 || grown > .17) raf = requestAnimationFrame(draw); else raf = 0
  }
  $effect(() => { on; size; cv; cancelAnimationFrame(raf); last = performance.now(); raf = requestAnimationFrame(draw); return () => cancelAnimationFrame(raf) })
</script>
<button class="orb" class:on style:--z="{size}px" {onclick} aria-pressed={on} aria-label={label}><canvas bind:this={cv} aria-hidden="true"></canvas><span>{@render children?.()}</span></button>
<style>.orb{position:relative;width:var(--z);height:var(--z);border-radius:50%;display:grid;place-items:center;flex:none;transition:transform .7s var(--sp);color:var(--ink);outline-offset:14px}.orb:hover{transform:scale(1.02)}.orb:active{transform:scale(.94);transition-duration:.14s}canvas{position:absolute;left:-55%;top:-55%;width:210%;height:210%;pointer-events:none}span{position:relative;display:grid;justify-items:center;gap:6px;font:var(--lean) 22px/1.2 var(--disp)}span :global(svg){width:44px;height:44px}</style>
