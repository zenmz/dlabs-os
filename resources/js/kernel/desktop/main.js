import { mount } from 'svelte';
import Desktop from './Desktop.svelte';
import { initNotifyHost } from '../notify/host.js';
import { initPackageBoot } from '../sdk/bootLoader.js';
import { initP2pDProjectNotify } from './p2pDProjectNotify.js';
import { openIntent } from './intentStore.js';
import { ready as pluginsReady } from './pluginRegistry.js';

document.addEventListener('contextmenu', (event) => event.preventDefault());

mount(Desktop, {
    target: document.getElementById('desktop'),
});

initNotifyHost();
initPackageBoot();
// OS notification for incoming DProject task assignments, independent of an open DProject window.
initP2pDProjectNotify();

const rawIntent = new URLSearchParams(window.location.search).get('intent');
if (rawIntent) {
    try {
        const parsed = JSON.parse(rawIntent);
        pluginsReady().then(() => {
            openIntent(parsed);
            const url = new URL(window.location.href);
            url.searchParams.delete('intent');
            window.history.replaceState({}, '', url.pathname + url.search + url.hash);
        });
    } catch { /* ignore malformed intent query */ }
}
