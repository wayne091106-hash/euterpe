<script>
  // Keeps the world it was made with, so the one that fades out stays itself while the next one comes in.
  import { untrack } from 'svelte'; let { world, ...rest } = $props(); const [World, place] = untrack(() => world)
</script>
<World {...rest} {place} />
