import { mount, unmount } from 'svelte';
import Today from './Today.svelte';

export const surfaces = [{ id: 'today', kind: 'rail', order: 0 }];

const instances = new Map();

export function mountSurface(surfaceId, container, ctx) {
    if (surfaceId !== 'today') {
        throw new Error(`Surface "${surfaceId}" is unknown to the dcalendar-today widget`);
    }
    instances.set(surfaceId, mount(Today, { target: container, props: { ctx } }));
}

export function unmountSurface(surfaceId) {
    const instance = instances.get(surfaceId);
    if (instance) {
        unmount(instance);
        instances.delete(surfaceId);
    }
}
