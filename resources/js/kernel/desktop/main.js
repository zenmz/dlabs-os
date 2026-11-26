import { mount } from 'svelte';
import Desktop from './Desktop.svelte';
import { initNotifyHost } from '../notify/host.js';
import { initPackageBoot } from '../sdk/bootLoader.js';
import { initP2pDProjectNotify } from './p2pDProjectNotify.js';

document.addEventListener('contextmenu', (event) => event.preventDefault());

mount(Desktop, {
    target: document.getElementById('desktop'),
});

initNotifyHost();
initPackageBoot();
// OS notification for incoming DProject task assignments, independent of an open DProject window.
initP2pDProjectNotify();
