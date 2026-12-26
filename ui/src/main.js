import '@fontsource-variable/noto-serif-tc'
import '@fontsource-variable/noto-serif-sc'
import '@fontsource-variable/noto-serif-jp'
import './app.css'
import { mount } from 'svelte'
import App from './App.svelte'
import Words from './Words.svelte'
import { boot } from './lib/store.svelte.js'
boot().finally(() => mount(location.hash === '#words' ? Words : App, { target: document.getElementById('app') }))
