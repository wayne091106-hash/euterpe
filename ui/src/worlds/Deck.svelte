<script>
  // The keys of every player. Worlds differ in light and matter; the keys keep one order, one size and one place, so a hand finds them blind.
  import Icon from '../parts/Icon.svelte'; import Pipes from '../parts/Pipes.svelte'; import Volume from '../parts/Volume.svelte'; import { fromName, left } from '../lib/from.js'
  import { s, t, api, toggle, skip, like, go, openTrackMenu, sleepMenu, mobile } from '../lib/store.svelte.js'
  let { d } = $props(); const n = $derived(s.now), tr = $derived(n.track), CYC = { off: 'all', all: 'one', one: 'off' }
  const src = $derived(fromName(n.from)); $effect(() => () => s.sheet = false)
</script>
{#snippet b(icon, label, f, lit, x)}<button class={['k', lit && 'lit', x]} aria-label={label} aria-pressed={lit} onclick={f}><Icon n={icon} /></button>{/snippet}
<div class="deck" class:tall={s.tall} style:--u={s.u}>
  <div class="shut">{@render b('down', t('close'), () => s.full = false)}</div>{#if src}<button class="src" onclick={() => s.sheet = true}><span class="cut">{t('from')} {src}</span>{#if left()}<i>{t('left_n', left())}</i>{/if}</button>{/if}
  <div class="ctl">{@render b('shuffle', t('shuffle'), () => api('shuffle', { on: !n.shuffle }), n.shuffle)}{@render b('prev', t('prev'), () => skip(-1))}<button class="play" aria-label={t(d.playing ? 'pause' : 'play')} onclick={toggle}><Pipes playing={d.playing} waiting={n.time.waiting} /></button>{@render b('next', t('next'), () => skip(1))}{@render b(n.repeat === 'one' ? 'one' : 'repeat', t(n.repeat === 'one' ? 'repeat_one' : 'repeat'), () => api('repeat', { mode: CYC[n.repeat] }), n.repeat !== 'off')}</div>
  <div class="end">{#if d.has}{@render b('lyrics', t('lyrics'), () => d.words = !d.words, d.words)}{/if}<button class={['k', 'hrt', n.liked && 'yes']} aria-label={t(n.liked ? 'unlike' : 'like')} aria-pressed={n.liked} onclick={() => like(tr, !n.liked)}><Icon n={n.liked ? 'like1' : 'like'} /></button>{@render b('versions', t('song_page'), () => go('song', { track: $state.snapshot(tr) }), false, 'opt')}{@render b('queue', t('coming'), () => s.sheet = !s.sheet, s.sheet)}{@render b('moon', t('sleep'), sleepMenu, !!n.sleep, 'opt')}{#if !mobile && !s.tall}<Volume bare />{/if}{@render b('more', t('more'), e => openTrackMenu(e, tr))}</div>
</div>
<style>
  .deck{position:absolute;inset:0;pointer-events:none;color:var(--k-ink,#f4f5fa)}.deck button{pointer-events:auto}
  .shut{position:absolute;top:6px;left:28px}.ctl{position:absolute;left:50%;bottom:28px;transform:translateX(-50%) scale(var(--u));transform-origin:50% 100%;display:flex;align-items:center;gap:6px}.end{position:absolute;right:28px;bottom:36px;transform:scale(var(--u));transform-origin:100% 100%;display:flex;align-items:center;gap:2px}
  .k{width:44px;height:44px;border-radius:50%;display:grid;place-items:center;position:relative;color:var(--k-dim,rgb(230 234 246/.88));transition:background-color .14s,color .14s,transform .28s cubic-bezier(.2,.9,.25,1.2)}.k :global(svg){width:22px;height:22px}.k:hover{background:var(--k-hover,rgb(214 222 255/.13));color:var(--k-ink,#fff)}.k:active{background:var(--k-press,rgb(214 222 255/.24));transform:scale(.88);transition-duration:.05s}.lit{color:var(--k-lit,var(--k-ink,#fff))}.lit:after{content:"";position:absolute;bottom:4px;width:4px;height:4px;border-radius:50%;background:currentColor}
  .play{width:60px;height:60px;border-radius:50%;margin:0 10px;display:grid;place-items:center;background:var(--p-bg,#f4f5fa);color:var(--p-ink,#14161e);box-shadow:inset 0 0 0 1.4px var(--p-line,transparent);transition:background-color .14s,transform .28s cubic-bezier(.2,.9,.25,1.2)}.play :global(svg){width:32px;height:32px}.play:hover{transform:scale(1.05);background:var(--p-hover,var(--p-bg,#fff))}.play:active{transform:scale(.92);transition-duration:.05s}
  .hrt.yes{color:var(--k-seal,oklch(.7 .19 20))}.hrt.yes :global(svg){animation:beat .62s var(--sm)}
  .src{position:absolute;top:13px;left:50%;transform:translateX(-50%);max-width:min(460px,38vw);height:30px;display:flex;align-items:center;gap:12px;font-size:14px;font-weight:500;color:var(--k-dim,rgb(230 234 246/.88));text-shadow:var(--k-halo,0 0 10px rgb(5 7 14/.7),0 0 2px rgb(5 7 14/.6));transition:color .2s}.src i{font-style:normal;flex:none;opacity:.82}.src:hover{color:var(--k-ink,#fff)}.src:hover span{text-decoration:underline;text-decoration-thickness:1px;text-underline-offset:4px}
  /* Set by the scene, key by key: the ground below this one is light. */
  .deck :global(:is([data-dk],.vol:has([data-dk]))){--k-ink:#15181d;--k-dim:rgb(21 24 29/.86);--k-hover:rgb(21 24 29/.1);--k-press:rgb(21 24 29/.2);--p-ink:#15181d;--p-line:rgb(21 24 29/.9);--p-hover:rgb(21 24 29/.08);--k-halo:0 0 8px rgb(255 255 255/.5);color:var(--k-ink)}.deck .hrt.yes:global([data-dk]){color:oklch(.52 .21 20)}
  /* Half on light, half on dark. */
  .deck :global([data-mix] svg){filter:drop-shadow(0 0 1px rgb(5 7 14/.95)) drop-shadow(0 0 5px rgb(5 7 14/.7))}
  .deck :focus-visible{outline:2px solid var(--k-ring,var(--k-ink,#fff));outline-offset:2px;border-radius:50%}
  .tall .shut{top:calc(var(--st) + 4px);left:8px}.tall .src{top:calc(var(--st) + 11px);max-width:calc(100vw - 132px)}.tall .ctl{left:20px;right:20px;bottom:calc(74px + var(--sb));transform:none;justify-content:space-between;gap:0}.tall .end{left:10px;right:10px;bottom:calc(14px + var(--sb));transform:none;justify-content:space-between}
  @media(max-width:1000px){.deck:not(.tall) .opt{display:none}.deck:not(.tall) .ctl{gap:0}.deck:not(.tall) .play{margin:0 6px}}
</style>
