import { svelte } from '@sveltejs/vite-plugin-svelte'
export default { plugins: [svelte({ onwarn: (w, f) => w.code.startsWith("class_directive") || f(w) })], base: './', build: { target: 'es2022', cssMinify: true, assetsInlineLimit: 0, chunkSizeWarningLimit: 900 }, server: { port: 5199, strictPort: true } }
