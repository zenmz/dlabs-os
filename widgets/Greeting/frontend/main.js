import { mount, unmount } from 'svelte';
import Greeting from './Greeting.svelte';

export const surfaces = [{ id: 'greeting', kind: 'overlay', order: 1 }];

const COMPONENTS = { greeting: Greeting };

const instances = new Map();

export function mountSurface(surfaceId, container, ctx) {
    const Component = COMPONENTS[surfaceId];
    if (!Component) {
        throw new Error(`Surface "${surfaceId}" is unknown to the greeting widget`);
    }
    instances.set(surfaceId, mount(Component, { target: container, props: { ctx } }));
}

export function unmountSurface(surfaceId) {
    const instance = instances.get(surfaceId);
    if (instance) {
        unmount(instance);
        instances.delete(surfaceId);
    }
}
