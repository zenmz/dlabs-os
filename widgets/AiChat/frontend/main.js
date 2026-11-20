import { mount, unmount } from 'svelte';
import AiChat from './AiChat.svelte';

export const surfaces = [{ id: 'panel', kind: 'overlay', order: 1 }];

const COMPONENTS = { panel: AiChat };

const instances = new Map();

export function mountSurface(surfaceId, container, ctx) {
    const Component = COMPONENTS[surfaceId];
    if (!Component) {
        throw new Error(`Surface "${surfaceId}" is unknown to the ai-chat widget`);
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
