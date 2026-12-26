<script>
 
  import { s, t } from '../lib/store.svelte.js'; let d = $state(), v = $state('')
  $effect(() => { if (s.ask && d) { v = s.ask.value ?? ''; d.showModal(); d.querySelector('input,button.main')?.select?.() } })
  const ok = e => { e.preventDefault(); const a = s.ask; if (!a.plain && !v.trim()) return; s.ask = null; a.done(v.trim()) }
</script>
{#if s.ask}<dialog class="glass" bind:this={d} class:tv={s.now.embed && s.narrow} onclose={() => s.ask = null} onpointerdown={e => e.target === d && d.close()}><form onsubmit={ok}><h2>{s.ask.title}</h2>{#if !s.ask.plain}<input class="line" bind:value={v} maxlength="80" aria-label={s.ask.title} />{/if}<div><button type="button" class="btn" onclick={() => d.close()}>{t('cancel')}</button><button class="btn main">{s.ask.ok ?? t('store')}</button></div></form></dialog>{/if}
<style>.main:before{background:var(--hot)!important}dialog{margin:auto;border:0;padding:28px 30px 22px;width:min(420px,90vw);color:var(--ink);border-radius:26px;animation:in .5s var(--sm)}@keyframes in{from{opacity:0;transform:scale(.94) translateY(12px)}}dialog::backdrop{background:rgb(var(--shade)/.32)}/* Kept off the official player. */ .tv{margin:auto auto 12px}.tv::backdrop{background:none}form{display:grid;gap:18px}div{display:flex;gap:32px;justify-content:flex-end}.main{color:var(--hot);font-weight:600}</style>
