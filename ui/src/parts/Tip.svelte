<script>
  // The one place where hints are drawn. A small control without visible words shows its name, a shortened text shows itself in full.
  import { t } from '../lib/store.svelte.js'; import { seen as fade } from '../lib/pop.js'
  const KEYS = { play: 'Space', pause: 'Space', next: 'Ctrl →', prev: 'Ctrl ←', like: 'Ctrl L', unlike: 'Ctrl L', find: '/', close: 'Esc', volume: 'Ctrl ↑ ↓' }, WAIT = 480
  let tip = $state(null), el = $state(), at = $state([0, 0]), cur = null, timer, seen = 0
  const words = e => [...e.childNodes].some(n => n.nodeType === 3 ? n.data.trim() : n.nodeType === 1 && !n.closest('svg,[aria-hidden=true],.sr') && n.textContent.trim())
  function read(e) {
    const c = e.closest('[data-tip]'); if (c) return c.dataset.tip && [c, c.dataset.tip]
    const x = e.closest('.cut,.two'); if (x && (x.scrollWidth > x.clientWidth + 1 || x.scrollHeight > x.clientHeight + 3)) return [x, x.textContent.trim()]
    const b = e.closest('button[aria-label],a[aria-label]'); return b && !('quiet' in b.dataset) && !words(b) && Math.min(b.offsetWidth, b.offsetHeight) < 96 && [b, b.ariaLabel]
  }
  const hide = () => { clearTimeout(timer); if (tip) seen = performance.now(); tip = null; cur = null }
  function over(e) { if (e.pointerType !== 'mouse' || e.buttons) return; const r = e.target.closest && read(e.target); if (!r) return hide(); if (r[0] === cur) return; const quick = tip || performance.now() - seen < 260; hide(); cur = r[0]; timer = setTimeout(() => show(r[0], r[1]), quick ? 40 : WAIT) }
  function show(e, text) { if (!e.isConnected) return; const k = Object.keys(KEYS).find(k => t(k) === text); tip = { e, text, key: k && e.closest('[data-band],.deck,.win,header') ? KEYS[k] : '' } }
  // It opens on the side with room and keeps clear of the official player, which nothing may cover.
  $effect(() => { if (!tip || !el) return; const r = tip.e.getBoundingClientRect(), w = el.offsetWidth, h = el.offsetHeight, v = document.getElementById('yt')?.getBoundingClientRect(), x = Math.max(8, Math.min(innerWidth - w - 8, r.left + (r.width > 260 ? 0 : (r.width - w) / 2))), up = r.top - h - 8, dn = r.bottom + 8, hit = y => v && x < v.right && x + w > v.left && y < v.bottom && y + h > v.top, l = (r.top > innerHeight / 2 ? [up, dn] : [dn, up]).filter(y => y > 4 && y + h < innerHeight - 4); const y = l.find(y => !hit(y)); y === undefined ? tip = null : at = [x, y] })
</script>
<svelte:window onpointerover={over} onpointerdowncapture={hide} onkeydowncapture={hide} onscrollcapture={hide} onblur={hide} />
<svelte:document onpointerleave={hide} />
{#if tip}<div class="tip glass" bind:this={el} aria-hidden="true" transition:fade={{ ms: 140 }} style:transform="translate({at[0]}px,{at[1]}px)"><span>{tip.text}</span>{#if tip.key}<kbd>{tip.key}</kbd>{/if}</div>{/if}
<style>.tip{position:fixed;left:0;top:0;z-index:120;max-width:340px;display:flex;gap:10px;align-items:center;padding:7px 14px;border-radius:12px;color:var(--ink);font:500 13px/1.45 var(--sans);pointer-events:none;overflow-wrap:anywhere}kbd{font:500 12px var(--sans);color:var(--ink2);white-space:nowrap}</style>
