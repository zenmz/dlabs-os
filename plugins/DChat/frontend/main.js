// Entry point plugin DChat — kontrak mount/unmount standar workspace DLabsOS.
// Kernel memanggil mount(container, ctx); ctx = objek yang dirakit Window.svelte.
import { mount, unmount } from 'svelte';
import App from './App.svelte';
import { createInstanceMap } from './lib/instances.js';

const instances = createInstanceMap({ unmount });

export function mountPlugin(container, ctx) {
    instances.release(container);
    instances.add(container, mount(App, { target: container, props: { ctx } }));
}

export function unmountPlugin(container) {
    const instance = instances.take(container);
    if (instance) unmount(instance);
}

export { mountPlugin as mount, unmountPlugin as unmount };
