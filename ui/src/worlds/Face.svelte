<script>
  // The picture of the song. It stays until the next one is ready, so a change of song is never a black hole.
  import { untrack } from 'svelte'; import { art, shapeOf, learn, wide } from '../lib/store.svelte.js'; import { grow, frame } from '../lib/frame.js'
  let { track, square = false, wash = false } = $props(); let n = 0
  const one = x => ({ id: x.id, cover: x.cover, src: art(x.cover, 1200), low: art(x.cover, wash ? 60 : 240), sq: square && wash }), fit = (x, e) => { learn(x.cover, e); const a = e.naturalWidth / e.naturalHeight, k = grow(a, shapeOf(x), wide(x) ? 16 / 9 : 1, frame(e, shapeOf(x))); e.style.scale = k > 1.001 ? k : '' }
  let l = $state.raw([untrack(() => one(track))])
  $effect(() => { const x = one(track), k = ++n; if (untrack(() => l.at(-1)?.id === x.id)) return; const im = new Image(); im.crossOrigin = 'anonymous'; im.src = x.src; const put = () => { if (k !== n) return; l = [...l.slice(-1), x]; setTimeout(() => { if (k === n) l = l.slice(-1) }, 460) }; im.decode().then(put, put) })
</script>
{#each l as x, i (x.id)}<span class:new={i > 0 || n > 1} style:background-image={wash ? null : `url("${x.low}")`}>{#if wash}<img class="wash" src={x.low} alt="" />{/if}<img class:sq={x.sq} src={x.src} alt="" crossorigin="anonymous" onload={e => fit(x, e.target)} /></span>{/each}
<style>span,img{position:absolute;inset:0;width:100%;height:100%}span{overflow:hidden}span{background-size:cover;background-position:center}img{object-fit:cover}.new{animation:lit .36s}@keyframes lit{from{opacity:0}}.wash{filter:blur(28px) brightness(.55) saturate(1.2);transform:scale(1.2)}.sq{object-fit:contain}</style>
