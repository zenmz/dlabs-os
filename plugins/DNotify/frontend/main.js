import { mount, unmount } from 'svelte';
import App from './App.svelte';

const instances = new Map();

export function mountPlugin(container, ctx) {
    instances.set(container, mount(App, { target: container, props: { ctx } }));
}

export function unmountPlugin(container) {
    const instance = instances.get(container);
    if (instance) unmount(instance);
    instances.delete(container);
}

export { mountPlugin as mount, unmountPlugin as unmount };
