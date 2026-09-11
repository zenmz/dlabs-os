import { mount } from 'svelte';
import Desktop from './Desktop.svelte';
import { initP2pNotify } from './p2pNotify.js';
import { initP2pCallNotify } from './p2pCallNotify.js';
import { initP2pDProjectNotify } from './p2pDProjectNotify.js';

document.addEventListener('contextmenu', (event) => event.preventDefault());

mount(Desktop, {
    target: document.getElementById('desktop'),
});

// Notifikasi OS pesan DChat masuk saat tab di-background — lepas dari window DChat (WS-A).
initP2pNotify();
// Notifikasi panggilan masuk saat window DChat tertutup — listener call kernel-level.
initP2pCallNotify();
// Notifikasi assignment task DProject masuk — lepas dari window DProject terbuka.
initP2pDProjectNotify();
