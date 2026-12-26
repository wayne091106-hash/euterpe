<script module>
  // Stills of the places, and where the picture stands in each, in per cent of the still.
  const F = import.meta.glob('../worlds/stills/*.webp', { eager: true, query: '?url', import: 'default' }), at = (k, light) => F[`../worlds/stills/${k}-${light ? 'light' : 'dark'}.webp`] ?? F[`../worlds/stills/${k}.webp`]
  const SEAT = { field: [13.1, 25.08, 23.92, 42.51], sail: [21.96, 6.82, 27.08, 48.15], ecl: [26.53, 15.63, 26.93, 47.88], rain: [49.5, 22.01, 25, 44.44], dome: [24.3, 26.23, 23.4, 41.6], roof: [25.56, 19.58, 25.87, 45.99] }
</script>
<script>
  // A small still of each player with the picture of the song that is playing. `auto` shows three of them side by side.
  import { s, art, dark } from '../lib/store.svelte.js'; let { kind } = $props(); const u = $derived(s.now.track ? art(s.now.track.cover, 240) : ''), q = $derived(SEAT[kind])
</script>
<span class={['wo', kind]}>{#if kind === 'auto'}{#each ['sail', 'rain', 'dome'] as k, i}<b style:background-image="url({at(k, !dark())})" style:background-position-x={['34%', '12%', '82%'][i]}></b>{/each}
  {:else}{#if q}<img src={at(kind, !dark())} alt="" decoding="async" />{/if}<i style={q ? `left:${q[0]}%;top:${q[1]}%;width:${q[2]}%;height:${q[3]}%` : null} style:background-image={u ? `url("${u}")` : null}></i>{/if}</span>
<style>
  .wo{position:relative;display:block;overflow:hidden;width:100%;aspect-ratio:16/9;background:var(--d1);box-shadow:0 0 0 1px var(--line)}img{position:absolute;inset:0;width:100%;height:100%}i{position:absolute;background:var(--d2,#222) center/cover}
  .auto{display:grid;grid-template-columns:repeat(3,1fr);gap:2px;background:var(--bg)}b{background-size:auto 100%}
  .plain{background:var(--g1);color:var(--ink)}.plain i{left:35%;top:16%;width:30%;height:53.300%}.plain:after{content:"";position:absolute;left:35%;right:35%;top:80%;height:2px;background:currentColor;opacity:.4}
</style>
