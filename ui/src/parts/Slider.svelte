<script>
  let { value, min = 0, max = 1, step = .01, label, text = v => v, oninput, onchange, vertical = false } = $props(); let el, held = $state(null); const v = $derived(held ?? value), k = $derived((v - min) / (max - min || 1))
  const snap = x => Math.min(max, Math.max(min, Math.round(x / step) * step))
  function down(e) { if (e.button) return; el.setPointerCapture(e.pointerId); const mv = e => { const r = el.getBoundingClientRect(); held = snap(min + (max - min) * (vertical ? 1 - (e.clientY - r.top) / r.height : (e.clientX - r.left) / r.width)); oninput?.(held) }; mv(e); const up = () => { el.removeEventListener('pointermove', mv); el.removeEventListener('pointerup', up); el.removeEventListener('pointercancel', up); onchange?.(held); held = null }; el.addEventListener('pointermove', mv); el.addEventListener('pointerup', up); el.addEventListener('pointercancel', up) }
  function key(e) { const d = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1, PageUp: 5, PageDown: -5 }[e.key]; const n = e.key === 'Home' ? min : e.key === 'End' ? max : d ? snap(v + d * step * (max - min > step * 40 ? 5 : 1)) : null; if (n === null) return; e.preventDefault(); e.stopPropagation(); oninput?.(n); onchange?.(n) }
</script>
<div bind:this={el} class="sl" class:vertical class:held={held !== null} role="slider" tabindex="0" aria-label={label} aria-valuemin={min} aria-valuemax={max} aria-valuenow={v} aria-valuetext={String(text(v))} aria-orientation={vertical ? 'vertical' : 'horizontal'} onpointerdown={down} onkeydown={key} style:--k={k}><i></i><b></b></div>
<style>
  .sl{position:relative;height:36px;flex:1;min-width:60px;touch-action:none;border-radius:3px}.sl:before,i{content:"";position:absolute;top:17px;height:2px;left:0;border-radius:1px}.sl:before{right:0;background:var(--hair)}i{width:calc(var(--k)*100%);background:var(--hot)}
  b{position:absolute;left:calc(var(--k)*(100% - 12px));top:12px;width:12px;height:12px;border-radius:50%;background:var(--hot);transition:scale .4s var(--sp)}.sl:hover b{scale:1.25}.held b,.held:hover b{scale:1.6}
  .vertical{width:32px;height:130px;min-width:0;flex:none}.vertical:before,.vertical i{left:15px;width:2px;top:0;height:100%}.vertical i{top:auto;bottom:0;height:calc(var(--k)*100%)}.vertical b{left:10px;top:auto;bottom:calc(var(--k)*(100% - 12px))}
</style>
