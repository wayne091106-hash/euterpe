<script>
  // Play and pause are the same two pipes: closed they point forward, open they stand apart.
  import { Spring } from '../lib/spring.js'
  let { playing, waiting = false } = $props(); let a = $state(''), b = $state('')
  const mix = (p, q, k) => p.map((v, i) => v + (q[i] - v) * k).map(v => v.toFixed(2)), d = m => `M${m[0]} ${m[1]}L${m[2]} ${m[3]}L${m[4]} ${m[5]}L${m[6]} ${m[7]}Z`
  const draw = k => { a = d(mix([8, 5, 13.700, 8.700, 13.700, 15.300, 8, 19], [7, 5.500, 10.200, 5.500, 10.200, 18.500, 7, 18.500], k)); b = d(mix([13.500, 8.600, 18.800, 12, 18.800, 12, 13.500, 15.400], [13.800, 5.500, 17, 5.500, 17, 18.500, 13.800, 18.500], k)) }
  const sp = new Spring(playing ? 1 : 0, 'pop', draw, .002); draw(sp.value); $effect(() => sp.to(playing ? 1 : 0))
</script>
<svg viewBox="0 0 24 24" fill="currentColor" stroke="currentColor" stroke-width="1.200" stroke-linejoin="round" aria-hidden="true" class:waiting><path d={a} /><path d={b} /></svg>
<style>.waiting{animation:wait 1.100s ease-in-out infinite alternate}@keyframes wait{from{opacity:1}to{opacity:.35}}</style>
