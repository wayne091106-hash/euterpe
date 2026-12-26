<script>
  // The light a picture throws on the wall behind it. Drawn once from a tiny copy, then left alone.
  import { art } from '../lib/store.svelte.js'; import { image } from '../lib/tint.js'; let { track, amount = .5 } = $props(); let a = $state(), b = $state(), top = $state(0), n = 0
  const src = $derived(track?.cover); $effect(() => { const u = src; if (!u || !a) return; const k = ++n; image(art(u, 180)).then(i => { if (k !== n) return; const c = top ? a : b, g = c.getContext('2d'); g.filter = 'saturate(1.35)'; g.drawImage(i, 0, 0, 32, 18); top = top ? 0 : 1 }).catch(() => {}) })
</script>
<div class="g" style:--k={amount} aria-hidden="true"><canvas bind:this={a} width="32" height="18" class:on={!top}></canvas><canvas bind:this={b} width="32" height="18" class:on={top}></canvas></div>
<style>.g{position:absolute;inset:-24% -16% -20%;pointer-events:none;z-index:-1;-webkit-mask:radial-gradient(closest-side,#000 42%,transparent);mask:radial-gradient(closest-side,#000 42%,transparent)}canvas{position:absolute;inset:0;width:100%;height:100%;filter:blur(38px);opacity:0;transition:opacity .7s}.on{opacity:var(--k)}:global([data-dark=false]) .on{opacity:calc(var(--k)*.34)}</style>
