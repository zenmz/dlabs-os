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
