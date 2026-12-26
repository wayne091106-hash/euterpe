<script>
  // The head of a page: its name, one line about it, and everything that can be done here.
  let { title, sub = '', lang, children, lead } = $props()
</script>
<aside class="head"><div class="ti"><h1 class="big" {lang}>{title}</h1>{#if sub}<p class="dim" aria-live="polite">{sub}</p>{/if}{@render lead?.()}</div>{#if children}<div class="ctl">{@render children()}</div>{/if}</aside>
