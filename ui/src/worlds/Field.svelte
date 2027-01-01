<script>
  import { alone } from '../lib/from.js'
  // 星野. The picture stands on a screen in an open field. The song's star crosses the sky and sets when the song ends; take it by hand to go anywhere.
  import Deck from './Deck.svelte'; import Face from './Face.svelte'; import Verse from './Verse.svelte'
  import { s, ui, t, seek, go, play, api, hm, mobile } from '../lib/store.svelte.js'; import { untrack } from 'svelte'; import { known } from '../lib/tint.js'; import { Spring } from '../lib/spring.js'
  import { desk, fit, room as len, measure, flight } from './desk.svelte.js'; import { field, plot, place } from './field.js'; import { mix } from './core.js'
  let { p, onpull, onrelease } = $props(); let cv = $state(), star = $state(), plate = $state(), size = $state([innerWidth, innerHeight]), sky = null, k = 0, glow = 0
  const d = desk({ p: () => p, draw, onpull, onrelease, busy: f => way.f || sky && sky.g.age(f.now) < 1 && sky.g.ready }), way = new Spring(0, 'line', v => { k = v; d.wake() }, .001), fly = flight()
  const r = $derived(d.ratio), long = $derived(len(d.tr?.name) > 26), L = $derived(plot(size[0], size[1], { tv: d.seat, words: d.words, long, r })), base = $derived(plot(size[0], size[1], { tv: d.seat, long, r })), L0 = { ...plot(size[0], size[1]) }
  $effect(() => { way.to(d.words ? 1 : 0) }); $effect(() => { L; d.wake() })
  // While the lyrics open, the star's path draws in towards the screen. Only the arc moves, the land stays.
  // The hour the star sets stands on the grass, beside the parked cars and not on them.
  const setAt = $derived.by(() => { const a = L.sx + L.sw + 40 * L.k, b = a + 236 * L.k, w = 34 * L.k; return L.tall || end[0] < a - w || end[0] > b + w ? end[0] : b + w })
  const full = $derived(plot(size[0], size[1], { tv: d.seat, words: true, long, r }))
  function draw(f) {
    const a = base, b = full; for (const n in a) L0[n] = typeof a[n] === 'number' ? mix(a[n], b[n], k) : a[n]
    glow += ((f.held ? 1 : 0) - glow) * (1 - Math.exp(-f.dt / 70)); sky?.draw(f, L0, Math.min(1, p * 1.5) * sky.g.age(f.now), glow); const an = L0.a0 + L0.sweep * f.x, x = L0.px + L0.R0 * Math.cos(an), y = L0.py + L0.R0 * Math.sin(an)
    if (star && Math.abs(x - star.px) + Math.abs(y - star.py) > .08) { star.px = x; star.py = y; star.style.transform = `translate3d(${x.toFixed(2)}px,${y.toFixed(2)}px,0)` } const c = p > .6 ? '#f2f4fa' : null; if (s.cap !== c) s.cap = c
  }
  $effect(() => { if (!cv) return; try { sky = field(cv, d.wake); spread() } catch (e) { console.error(e) } const off = measure(cv, (w, h) => { if (!w) return; size = [w, h]; sky?.resize(w, h); spread(); fly.reset(); d.wake() }); return () => { off(); sky?.destroy(); sky = null; way.stop() } })
  $effect(() => { if (star) { star.px = star.py = -99 } }); $effect(() => { L.sx; L.sy; L.sw; L.sh; if (plate) { fly.reset(); fly.move(plate, p, 0, d.seat) } })
  // 我的星空: each song that was ever played is a star. Its hour is its place on the circle; pointing at its light tells its name.
  let who = $state.raw(null), said = $state(), heard = null, seat = [0, 0], down = [0, 0]
  $effect(() => { const n = setTimeout(async () => { const r = await api('sky', { from: 0 }).catch(() => null); if (!r) return; const by = new Map(); for (const [at, i] of r.marks) { const x = by.get(i) ?? { song: r.songs[i], n: 0, at: 0 }; x.n++; x.at = Math.max(x.at, at); by.set(i, x) } heard = [...by.values()].sort((a, b) => b.at - a.at).map(x => { const d = new Date(x.at); return { ...x, a: Math.round((d.getHours() * 60 + d.getMinutes()) / 1440 * 255), c: known(x.song.cover ?? '')?.find(c => Math.hypot(c[1], c[2]) > .03) } }); spread() }, 900); return () => clearTimeout(n) })
  const spread = () => { if (!heard || !sky) return; const P = untrack(() => base), far = Math.max(Math.hypot(P.px, P.py), Math.hypot(P.w - P.px, P.py)) / P.k / 3.4; sky.songs(place(heard, far)) }
  const see = (e, reach) => { const o = e.target; if (p < 1 || !sky || d.words && o.closest('.sheet') || o.closest('button,.star,.scr,.sheet,[data-seek],[role=slider]')) return null; const r = d.root.getBoundingClientRect(); seat = [e.clientX - r.left, e.clientY - r.top]; return sky.find(L0, d.f.x, seat[0], seat[1], reach) }
  const show = x => { if (x === who) return; who = x; if (sky) sky.pick = x?.j ?? -1; d.wake() }
  const point = e => { if (e.pointerType === 'mouse' && !e.buttons) show(see(e, 7)); if (who && said) set() }, set = () => { const w = said.offsetWidth, h = said.offsetHeight; said.style.transform = `translate3d(${Math.max(12, Math.min(size[0] - w - 12, seat[0] + 14))}px,${Math.max(12, seat[1] - h - 12)}px,0)` }
  const press = e => { if (Math.hypot(e.clientX - down[0], e.clientY - down[1]) > 6) return; if (mobile) { if (!e.target.closest('.told')) show(see(e, 22)) } else { const x = see(e, 7); if (x) alone(x.song) } }
  const when = x => { const D = new Date(x.at), y = D.getFullYear() !== new Date().getFullYear(); return new Intl.DateTimeFormat(ui.lang, { year: y ? 'numeric' : undefined, month: 'long', day: 'numeric' }).format(D) + ' ' + hm(x.at) }
  $effect(() => { if (who && said) set() }); $effect(() => { if (p < 1) untrack(() => show(null)) })
  const at = (x, y) => { let a = Math.atan2(y - L.py, x - L.px) - L.a0; const back = (Math.PI * 2 - L.sweep) / 2; while (a > L.sweep + back) a -= Math.PI * 2; while (a < -back) a += Math.PI * 2; return a / L.sweep }, hold = e => d.seize(e, at)
  const on = u => { const a = L.a0 + L.sweep * u; return `${(L.px + L.R0 * Math.cos(a)).toFixed(1)} ${(L.py + L.R0 * Math.sin(a)).toFixed(1)}` }, arc = $derived(`M${on(0)}A${L.R0} ${L.R0} 0 ${L.sweep > Math.PI ? 1 : 0} 1 ${on(1)}`), end = $derived(on(1).split(' ').map(Number))
  const n = $derived(d.n), tr = $derived(d.tr), room = $derived(L.tall ? L.w - L.pad * 2 : Math.min(2 * (L.px - 24), L.w * .56)), side = $derived(L.tall ? L.w - L.pad * 2 - 60 : L.w - L.pad - Math.max(L.px + room / 2 + 28, L.w * .5)), left = $derived(d.held !== null && L.px + L.R0 * Math.cos(L.a0 + L.sweep * (d.held / d.dur)) > L.w - 130 || L.tall && d.f.q > .5 && d.held === null && (n.time.pos / d.dur) > .62 || L.tall && d.held / d.dur > .62)
  const ts = $derived(L.tall ? fit(tr.name, side, 27 * Math.min(1.3, L.k), 16, 2) : fit(tr.name, side, 40 * L.k, 17, 2, 1.12)), u = $derived(L.tall ? 1 : Math.max(1, Math.min(1.5, L.k))), lift = $derived(188 + Math.min(L.tall ? 2 : 3, Math.ceil(len(tr.name) * ts * 1.12 / side)) * ts * 1.24), crowd = $derived(L.tall || Math.min(3, Math.ceil(len(tr.name) * ts * 1.2 / side)) * ts * 1.24 > L.h - L.hz - 152 * u), ls = $derived(fit(d.now, room, (L.tall ? 23 : 28) * Math.min(1.7, L.k), 15, 2, 1.08))
</script>
<div class={['field', L.tall && 'tall', d.words && 'read', d.seat && 'tv', who && 'sees']} role="presentation" onpointermove={point} onpointerleave={() => show(null)} onpointerdowncapture={e => down = [e.clientX, e.clientY]} onclick={press} bind:this={d.root} style:--k={L.k} style:--u={u} style:--pad="{L.pad}px" style:--show={d.f && Math.max(0, Math.min(1, (p - .45) / .55))} style:--hz="{L.hz}px" style:--sx="{L.sx}px" style:--sy="{L.sy}px" style:--sw="{L.sw}px" style:--sh="{L.sh}px" style:--px="{L.px}px" style:--room="{room}px" style:--side="{side}px" style:--lift="{lift}px" >
  <div class="bed" style:opacity={Math.min(1, p * 1.5)}></div><canvas bind:this={cv} aria-hidden="true"></canvas>
  <div class="scr" bind:this={plate}>{#if d.seat}<div id="tv"></div>{:else}<Face track={tr} />{/if}</div>
  <div class="over">
    <svg aria-hidden="true"><path d={arc} data-seek onpointerdown={hold} /></svg>
    <div class={['star', d.held !== null && 'held', left && 'left']} bind:this={star} {...d.slider} onpointerdown={hold}><span class="tm">{d.lab}{#if crowd}<i>{d.end}</i>{/if}</span></div>
    {#if !crowd}<span class="set" style:left="{setAt}px">{t('sets_at', d.end)}</span>{/if}
    <div class="line" lang={d.llang} style:font-size="{ls}px">{#if d.cur >= 0 && d.timed.length && !d.words}{#key d.cur}<button onclick={() => seek(d.timed[d.cur].at)} tabindex="-1">{d.now}</button>{/key}{/if}</div>
    {#if d.words}<Verse {d} {...L.tall ? { side: 'low', top: d.seat ? L.sy + L.sh + 40 : 122, foot: 150, over: !d.seat } : { from: Math.max(L.px + full.R0 + 104, L.w * .6 + 20), wide: Math.min(720, L.w - Math.max(L.px + full.R0 + 104, L.w * .6 + 20) - 40), top: 60, foot: lift - 10 }} />{/if}
    <div class="who"><h1 lang={d.lang} style:font-size="{ts}px">{tr.name}</h1><p><button class="by" onclick={() => tr.artistId && !tr.video ? go('open', { id: tr.artistId, kind: 'artist' }) : go('find', { q: tr.by })}>{tr.by}</button>{#if tr.note}<em>{tr.note}</em>{/if}{#if d.words && L.tall}<span class="at">{d.lab}<i>{d.end}</i></span>{/if}</p></div>
    {#if who}<button class="told" bind:this={said} tabindex="-1" onclick={() => { const x = who; show(null); alone(x.song) }}><b>{who.song.name}</b><span>{who.song.by}</span><small>{when(who)}　{t('plays', who.n)}</small></button>{/if}
    <Deck {d} />
  </div>
</div>
<style>
  .field{position:absolute;inset:0;overflow:hidden;touch-action:none;color:#f4f3ee;font-weight:300;--dim:rgb(226 231 243/.86);--k-lit:#ffe0ab;--p-bg:rgb(244 243 238/.1);--p-hover:rgb(244 243 238/.2);--p-ink:#f6f5f0;--p-line:rgb(244 243 238/.82);font-family:var(--sans)}.bed{position:absolute;inset:0;background:linear-gradient(#070912,#141a2e 72%,#05060b 73%)}canvas,.over{position:absolute;inset:0;width:100%;height:100%}.over{opacity:var(--show);pointer-events:none}.over :is(button,.star,path,.roll){pointer-events:auto}
  .scr{position:absolute;left:var(--sx);top:var(--sy);width:var(--sw);height:var(--sh);background:#04050a;box-shadow:0 0 0 calc(6px*var(--k)) #04050a;overflow:hidden}.tall .scr{box-shadow:0 0 0 4px #04050a}#tv{position:absolute;inset:0}
  svg{position:absolute;inset:0;width:100%;height:100%;overflow:visible}path{fill:none;stroke:transparent;stroke-width:44;pointer-events:stroke!important;cursor:pointer}.star{position:absolute;left:-28px;top:-28px;width:56px;height:56px;border-radius:50%;cursor:grab;touch-action:none}.star:active{cursor:grabbing}.star:focus-visible{outline:2px solid #fff;outline-offset:-10px;border-radius:50%}
  .tm i{font-style:normal;color:var(--dim);margin-inline-start:.5em;font-size:.86em}.tm{position:absolute;left:47px;top:50%;transform:translateY(-50%);transform-origin:0 50%;font-size:calc(15px*var(--u));font-weight:400;line-height:1;white-space:nowrap;transition:transform .16s cubic-bezier(.2,.8,.2,1);text-shadow:0 0 6px #05070e,0 0 2px #05070e}.held .tm{transform:translateY(-50%) scale(1.9)}.left .tm{left:auto;right:47px;transform-origin:100% 50%}
  .set{position:absolute;top:calc(var(--hz) + 7px);transform:translateX(-50%);font-size:calc(13px*var(--u));font-weight:400;color:var(--dim);white-space:nowrap;text-shadow:0 0 5px #05070e}
  
  .sees{cursor:pointer}.told{position:absolute;left:0;top:0;max-width:min(320px,70vw);text-align:start;display:grid;line-height:1.5;padding:8px 12px;border-radius:12px;background:rgb(6 8 17/.8);animation:in .14s}.over .told{pointer-events:none}.tall .told{pointer-events:auto}.told b{font-size:15px;font-weight:500}.told span,.told b{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.told span{font-size:13px;font-weight:400;color:var(--dim)}.told small{font-size:12px;font-weight:400;color:#ffe0ab}
  .field :focus-visible{outline:2px solid #fff;outline-offset:1px}
  .line{position:absolute;left:var(--px);width:var(--room);transform:translateX(-50%);top:calc(var(--hz) + 36px);bottom:calc(92px*var(--u));display:grid;place-items:center;text-align:center;line-height:1.42;letter-spacing:.04em}.line button{max-width:100%;text-wrap:balance;word-break:auto-phrase;overflow-wrap:anywhere;animation:up .34s cubic-bezier(.2,.7,.1,1);text-shadow:0 1px 8px rgb(3 5 12/.85),0 0 2px rgb(3 5 12/.7);padding:2px 8px;border-radius:6px}@keyframes up{from{opacity:0;transform:translateY(8px)}}
  .who{position:absolute;right:40px;bottom:calc(36px + 58px*var(--u));width:var(--side);text-align:right}h1{font-family:inherit;font-weight:200;line-height:1.24;letter-spacing:.06em;margin-right:-.06em;text-wrap:balance;word-break:auto-phrase;overflow-wrap:anywhere;display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:3;overflow:hidden;padding-bottom:.1em}.who p{display:flex;gap:10px;justify-content:flex-end;align-items:baseline;font-size:calc(15px*var(--u));font-weight:400;margin-top:4px;color:var(--dim)}.by{overflow:hidden;text-overflow:ellipsis;white-space:nowrap;min-width:0;border-radius:4px;min-height:28px}.by:hover{color:#fff}em{font-style:normal;flex:none;font-size:13px}
  
  
  .read .who{z-index:1}
  .tall .line{top:calc(var(--sy) + var(--sh) + 6px);bottom:calc(var(--lift) + var(--sb))}.tall h1{-webkit-line-clamp:2}.tall .who{left:20px;right:auto;bottom:calc(152px + var(--sb));text-align:left;width:var(--side)}.tall .who p{justify-content:flex-start;margin-top:2px}
  .tall.tv.read .who{display:none}.tall.read:not(.tv) .who{top:calc(var(--st) + 54px);bottom:auto;width:auto;right:20px}.tall.read:not(.tv) .star{visibility:hidden}.at{font-weight:500;font-variant-numeric:tabular-nums;margin-left:12px}.at i{font-style:normal;opacity:.75;margin-left:.5em}.tall.read:not(.tv) h1{font-size:20px!important;-webkit-line-clamp:1}
</style>
