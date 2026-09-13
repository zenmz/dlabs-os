// Entry point plugin DChat — kontrak mount/unmount standar workspace DLabsOS.
// Kernel memanggil mount(container, ctx); ctx = objek yang dirakit Window.svelte.
import { mount, unmount } from 'svelte';
import App from './App.svelte';

let instance;

export function mountPlugin(container, ctx) {
    instance = mount(App, { target: container, props: { ctx } });
}

export function unmountPlugin() {
    if (instance) unmount(instance);
}

export { mountPlugin as mount, unmountPlugin as unmount };
