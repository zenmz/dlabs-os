// Paket widget "metrics" — SATU bundle berisi 4 surface: 3 kartu rail
// (CPU/Storage/Memory) + 1 window detail (System Monitor). Ketiga kartu + window
// berbagi satu metricsStore (singleton level-modul) → satu koneksi SSE ke daemon.
import { mount, unmount } from 'svelte';
import CPUWidget from './CPUWidget.svelte';
import StorageWidget from './StorageWidget.svelte';
import MemoryWidget from './MemoryWidget.svelte';
import SystemMonitorDetail from './SystemMonitorDetail.svelte';

export const surfaces = [
    { id: 'cpu', kind: 'rail', order: 1 },
    { id: 'storage', kind: 'rail', order: 2 },
    { id: 'memory', kind: 'rail', order: 3 },
    { id: 'system-monitor', kind: 'window', title: 'System Monitor', width: 460, height: 680 },
];

const COMPONENTS = {
    cpu: CPUWidget,
    storage: StorageWidget,
    memory: MemoryWidget,
    'system-monitor': SystemMonitorDetail,
};

const instances = new Map();

export function mountSurface(surfaceId, container, ctx) {
    const Component = COMPONENTS[surfaceId];
    if (!Component) {
        throw new Error(`Surface "${surfaceId}" tidak dikenal di widget metrics`);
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
