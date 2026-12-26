<script>
  import { s, t } from '../lib/store.svelte.js'; const W = $derived([['up', t('play_next')], ['right', t('play_last')], ['down', t('aside')], ['left', t(s.flick && s.liked.has(s.flick.track.id) ? 'unlike' : 'like')]])
</script>
{#if s.flick}<div class="f" style:left="{s.flick.x}px" style:top="{s.flick.y}px" aria-hidden="true"><i></i>{#each W as [d, w]}<span class={["glass", d, s.flick.dir === d && 'on']}>{w}</span>{/each}</div>{/if}
<style>.f{position:fixed;z-index:96;pointer-events:none}i{position:absolute;width:10px;height:10px;margin:-5px;border-radius:50%;background:var(--hot)}span{position:absolute;white-space:nowrap;padding:8px 14px;border-radius:19px;color:var(--ink);font-size:14px;font-weight:600;translate:-50% -50%;transition:background-color .08s,scale .36s var(--sm)}.up{top:-52px}.down{top:52px}.right{left:26px;translate:0 -50%}.left{right:26px;translate:0 -50%}.on{background:var(--hot);color:var(--g0);scale:1.08}</style>
