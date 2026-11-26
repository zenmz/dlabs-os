import { mount, unmount } from 'svelte';
import Bell from './Bell.svelte';

export const surfaces = [{ id: 'bell', kind: 'rail', order: 3 }];

const instances = new Map();

export function mountSurface(surfaceId, container, ctx) {
    if (surfaceId !== 'bell') throw new Error(`NotifyBell: unknown surface ${surfaceId}`);
    instances.set(surfaceId, mount(Bell, { target: container, props: { ctx } }));
}

export function unmountSurface(surfaceId) {
    const instance = instances.get(surfaceId);
    if (instance) unmount(instance);
    instances.delete(surfaceId);
}
