// A minimised window still counts as visible for the page, so the program says when it is. Hiding the page itself would stop the official player.
export const sight = $state({ away: false })
export const unseen = () => document.hidden || sight.away
export const away = on => { if (sight.away === on) return; sight.away = on; document.dispatchEvent(new Event('visibilitychange')) }
addEventListener('focus', () => away(false))
