<script module>
  let kept = null // The charts change once a day; one answer serves every empty page.
</script>
<script>
  import { alone } from '../lib/from.js'
  // What an empty page offers: ways to bring songs in, and songs that play with one click.
  import { s, t, go, invoke, api, play, attempt, mobile, cloud } from '../lib/store.svelte.js'; import Pic from './Pic.svelte'; import Icon from './Icon.svelte'
  let { title, note = '', starts = true } = $props(); let fresh = $state(kept ?? [])
  if (!kept) api('charts').then(c => { const l = c.sections.flatMap(x => x.items); fresh = kept = [...l.filter(i => i.kind === 'track'), ...l.filter(i => i.kind !== 'track')].slice(0, 9) }).catch(() => {})
  const start = async x => { if (x.kind === 'track') return alone(x); const r = await attempt(api('browse', { id: x.id })), l = (r?.sections ?? []).flatMap(z => z.items).filter(i => i.kind === 'track'); if (l.length) play(l, 0, false, null, { k: 'open', id: x.id, kind: x.kind, name: x.title }) }
  const ways = $derived([...(s.cloud?.ready && !s.cloud.on ? [['cl_import', 'both', () => { go('settings', { k: 'st_account' }); if (!s.cloud.ask) cloud('on') }]] : []), ...[['st_in', 'versions', () => attempt(invoke('login', { title: t('st_in') }))], ['im_file_t', 'save', () => go('import')], ['im_link_t', 'plus', () => go('import')], ...(s.disk?.able ? [['files', 'folder', () => go('files')]] : [])].slice(mobile ? 1 : 0)])
</script>
<div class="none" class:top={!starts}><div><h1>{title}</h1>{#if note}<p class="dim">{note}</p>{/if}{#if starts}<div class="rs">{#each ways as [w, ic, f]}<button class="ro" onclick={f}><Icon n={ic} /><b>{t(w)}</b></button>{/each}</div>{/if}</div>
  {#if fresh.length}<div class="fr"><p class="dim">{t(starts ? 'fr_try' : 'charts_t')}</p><div>{#each fresh as x, i (x.id)}<button style:--i={i} onclick={() => start(x)} aria-label="{t('play')} {x.name ?? x.title}" data-tip={x.name ?? x.title}><Pic track={{ cover: x.cover }} fill sq size={360} r={24} eager /></button>{/each}</div></div>{/if}</div>
<style>
  .none{container-type:inline-size;grid-column:1/-1;height:100%;display:grid;grid-template-columns:minmax(0,1fr) minmax(0,min(440px,100vh - 380px));gap:64px;align-content:center;align-items:center;padding-bottom:4vh}h1+p{margin-top:10px}.rs{margin-top:28px;display:grid;gap:4px;justify-items:start}.ro{position:relative;display:flex;gap:20px;align-items:center;height:60px;font:var(--lean) 24px var(--disp);text-align:start;transition:transform .5s var(--sp)}.ro:hover b{text-decoration:underline;text-decoration-thickness:1px;text-underline-offset:7px}.ro:active{transform:scale(.97)}.ro :global(svg){color:var(--hot)}.ro b{font-weight:inherit}.ro :global(svg){width:22px;height:22px}
  .fr p{margin-bottom:12px;font-size:14px}.fr>div{display:grid;grid-template-columns:repeat(3,1fr);gap:4px}.fr button{transition:transform .46s var(--sm);animation:up .6s var(--sm) backwards;animation-delay:calc(var(--i)*24ms)}@keyframes up{from{opacity:0;transform:translateY(10px)}}.fr button:hover{transform:scale(1.03);z-index:1}.fr button:active{transform:scale(.97)}
  .top{align-content:start;align-items:start}
  @media(max-width:759px){.none{height:auto;grid-template-columns:minmax(0,1fr);gap:32px;padding:24px 0}.rs{margin-top:16px}}
</style>
