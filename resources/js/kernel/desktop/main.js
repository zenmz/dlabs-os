import { mount } from 'svelte';
import Desktop from './Desktop.svelte';
import { initP2pNotify } from './p2pNotify.js';
import { initP2pCallNotify } from './p2pCallNotify.js';
import { initP2pDProjectNotify } from './p2pDProjectNotify.js';

document.addEventListener('contextmenu', (event) => event.preventDefault());

mount(Desktop, {
    target: document.getElementById('desktop'),
});

// OS notification for incoming DChat messages while the tab is in background, independent of the DChat window (WS-A).
initP2pNotify();
// OS notification for incoming calls while the DChat window is closed; kernel-level call listener.
initP2pCallNotify();
// OS notification for incoming DProject task assignments, independent of an open DProject window.
initP2pDProjectNotify();
