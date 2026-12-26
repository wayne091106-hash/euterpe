<script>
  // Only the rows in view exist, so thousands of songs cost the same as twenty.
  let { items, row, height = 60, move = null } = $props(); const off = i => !move || i === move.i ? (move ? move.dy : 0) : i > move.i && i <= move.to ? -height : i < move.i && i >= move.to ? height : 0; let el, top = $state(0), vh = $state(900), box
  const from = $derived(Math.max(0, Math.floor(top / height) - 6)), to = $derived(Math.min(items.length, Math.ceil((top + vh) / height) + 6))
  $effect(() => { box = el.closest('.scroll'); if (!box) return; const f = () => { top = Math.max(0, box.getBoundingClientRect().top - el.getBoundingClientRect().top); vh = box.clientHeight }; f(); box.addEventListener('scroll', f, { passive: true }); const o = new ResizeObserver(f); o.observe(box); return () => { box.removeEventListener('scroll', f); o.disconnect() } })
</script>
<div bind:this={el} style:height="{items.length * height}px" style:position="relative" role="list">{#each items.slice(from, to) as it, i (it.key ?? it.id)}<div role="listitem" style="position:absolute;inset-inline:0;top:{(from + i) * height}px;height:{height}px;{move ? `transform:translateY(${off(from + i)}px);${from + i === move.i ? 'z-index:3' : 'transition:transform .4s var(--sm)'}` : ''}">{@render row(it, from + i)}</div>{/each}</div>
