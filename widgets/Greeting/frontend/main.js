// Paket widget "greeting" — satu surface overlay (sapaan + jam + pantun).
// Kontrak paket widget: export `surfaces` (metadata, sinkron dgn manifest.json)
// + mountSurface(surfaceId, container, ctx) + unmountSurface(surfaceId).
import { mount, unmount } from 'svelte';
import Greeting from './Greeting.svelte';

export const surfaces = [{ id: 'greeting', kind: 'overlay', order: 1 }];

const COMPONENTS = { greeting: Greeting };

// Handle instance Svelte per surface — disimpan di scope modul (pola sama
// dengan main.js plugin), unmountSurface tinggal baca dari sini.
const instances = new Map();

export function mountSurface(surfaceId, container, ctx) {
    const Component = COMPONENTS[surfaceId];
    if (!Component) {
        throw new Error(`Surface "${surfaceId}" tidak dikenal di widget greeting`);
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
