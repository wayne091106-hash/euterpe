<script>
  // The level of sound, the same in every place: a speaker, a line, and a number while it changes. Where there is little room the line comes out when the pointer is near, and the keys beside it make way.
  import Icon from './Icon.svelte'; import { s, t, volume, loud, mute, sound } from '../lib/store.svelte.js'; import { rise, sink } from '../lib/pop.js'
  let { bare = false } = $props(); let near = $state(false), grip = $state(false), line = $state(), k
  const come = on => { clearTimeout(k); k = setTimeout(() => near = on, on ? 90 : 420) }, open = $derived(near || grip || s.vol !== null); $effect(() => () => clearTimeout(k))
  function turn(e) { if (e.button) return; e.preventDefault(); e.stopPropagation(); const el = line; e.currentTarget.setPointerCapture(e.pointerId); grip = true; const at = e.currentTarget, mv = q => { const r = el.getBoundingClientRect(); volume((q.clientX - r.left) / r.width) }, up = q => { grip = false; at.removeEventListener('pointermove', mv); at.removeEventListener('pointerup', up); at.removeEventListener('pointercancel', up); if (!at.parentElement.matches(':hover')) come(false) }; mv(e); at.addEventListener('pointermove', mv); at.addEventListener('pointerup', up); at.addEventListener('pointercancel', up) }
  const key = e => { const d = { ArrowUp: .05, ArrowRight: .05, ArrowDown: -.05, ArrowLeft: -.05 }[e.key]; if (d && !e.ctrlKey) { volume(loud() + d); e.preventDefault(); e.stopPropagation() } }
  const wheel = e => { const f = q => { if (q.ctrlKey) return; q.preventDefault(); q.stopPropagation(); volume(loud() - Math.sign(q.deltaY || q.deltaX) * .04) }; e.addEventListener('wheel', f, { passive: false }); return () => e.removeEventListener('wheel', f) }
</script>
<span class={['vol', open && 'open', grip && 'grip', bare && 'bare']} role="group" aria-label={t('volume')} style:--v={loud()} onpointerenter={e => e.pointerType === 'mouse' && come(true)} onpointerleave={() => come(false)} onfocusin={() => come(true)} onfocusout={() => come(false)} {@attach wheel}>
  <button class="sp" aria-label={t(loud() ? 'mute' : 'unmute')} onclick={mute} onkeydown={key}><Icon n={loud() ? 'volume' : 'mute'} /></button>
  <span class="ln" role="slider" tabindex="0" aria-label={t('volume')} aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(loud() * 100)} aria-valuetext={sound(loud())} onpointerdown={turn} onkeydown={key}><i bind:this={line}><u></u><b></b>{#if grip || s.vol !== null}<em in:rise={{ y: 8, s: .8, ms: 260 }} out:sink={{ y: 5, s: .9 }}>{Math.round(loud() * 100)}</em>{/if}</i></span>
</span>
<style>
  .vol{display:flex;align-items:center;flex:none;--on:var(--hot);--off:var(--hair);pointer-events:auto}.bare{--on:currentColor;--off:color-mix(in srgb,currentColor 32%,transparent);color:var(--k-dim,rgb(230 234 246/.88))}
  .sp{width:44px;height:44px;display:grid;place-items:center;border-radius:50%;color:var(--k-dim,var(--ink2));transition:color .2s,background-color .2s,transform .5s var(--sp)}.sp :global(svg){width:22px;height:22px}.sp:hover{color:var(--k-ink,var(--ink))}.bare .sp{color:inherit}.bare .sp:hover{color:var(--k-ink,#fff)}.sp:active{transform:scale(.86);transition-duration:.12s}
  .ln{position:relative;height:44px;width:0;opacity:0;cursor:pointer;touch-action:none;transition:width .46s var(--sm),opacity .26s;outline-offset:-4px}.ln i{position:absolute;left:7px;right:9px;top:21px;height:2px;border-radius:1px;background:var(--off);font-style:normal}.ln u{position:absolute;inset:0;border-radius:1px;background:var(--on);transform-origin:0 0;transform:scaleX(var(--v))}
  .ln b{position:absolute;left:calc(var(--v)*100%);top:-5px;width:12px;height:12px;margin-left:-6px;border-radius:50%;background:var(--on);scale:.72;transition:scale .4s var(--sp)}.ln:hover b,.grip b,.ln:focus-visible b{scale:1}.grip b{scale:1.2}
  em{position:absolute;left:calc(var(--v)*100%);bottom:14px;width:44px;margin-left:-22px;text-align:center;font:600 13px/18px var(--sans);font-variant-numeric:tabular-nums;color:var(--k-ink,var(--ink));pointer-events:none}.bare em{color:var(--k-ink,#fff)}
  .open .ln,.ln:focus-visible{width:116px;opacity:1}@media(min-width:1180px){.ln{width:116px;opacity:1}}
</style>
