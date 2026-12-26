<script>
  // A cover in its own shape: 16:9 for videos, square for albums. Bars that are part of the file are never seen.
  import { untrack } from 'svelte'; import { art, wide, shapeOf, learn, drawn } from '../lib/store.svelte.js'; import { grow } from '../lib/frame.js'
  let { track, h = 0, size = 480, eager = false, fill = false, crop = false, sq = false, ratio = 0, r = 6 } = $props(); const src = $derived(track?.cover), url = $derived(art(src, size)), was = $derived(drawn.has(url)); let ok = $state(untrack(() => was)), bad = $state(false), own = $state(untrack(() => drawn.get(url) ?? 0)), n = 0, again; $effect.pre(() => { url; untrack(() => { ok = was; own = drawn.get(url) ?? 0; bad = false; n = 0 }); return () => clearTimeout(again) })
  // A picture that did not arrive is asked for again, twice: the network may only have been away for a moment.
  const miss = () => { bad = true; if (n < 2) again = setTimeout(() => bad = false, 3000 * 4 ** n++) }
  const true_ = $derived(shapeOf(track)), box = $derived(ratio || (sq ? 1 : wide(track) ? !crop && (fill || h >= 140) ? Math.min(2.4, true_) : 16 / 9 : 1)), k = $derived(own ? grow(own, true_, box) : 1)
  const done = e => { if (e.naturalWidth === 120 && /ytimg/.test(src)) { bad = true; return } learn(src, e); own = e.naturalWidth / e.naturalHeight; drawn.set(url, own); ok = true }
</script>
<span class="pic" class:fill style:height={h ? h + 'px' : null} style:border-radius="{r ? h && h < 70 ? 2 : 3 : 0}px" style:aspect-ratio={box.toFixed(3)}>{#if src && !bad}<img src={url} alt="" crossorigin="anonymous" class:ok class:was style:scale={k > 1.001 ? k.toFixed(4) : null} draggable="false" {@attach e => { if (e.complete && e.naturalWidth) done(e) }} loading={eager || was ? 'eager' : 'lazy'} decoding={was ? 'sync' : 'async'} onload={e => done(e.target)} onerror={miss} />{/if}</span>
<style>.pic{display:block;position:relative;flex:none;overflow:hidden;background:var(--g2)}.fill{width:100%;height:auto}img{width:100%;height:100%;object-fit:cover;opacity:0;transition:opacity .45s var(--sm);position:relative}.ok{opacity:1}.was{transition:none}</style>
