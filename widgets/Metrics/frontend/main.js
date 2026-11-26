import { mount, unmount } from 'svelte';
import OverviewWidget from './OverviewWidget.svelte';
import SystemMonitorApp from './SystemMonitorApp.svelte';
import { DETAIL_WINDOW } from './surfaces.js';

export const surfaces = [
    { id: 'overview', kind: 'rail', order: 1 },
    { id: DETAIL_WINDOW.pluginSlug, kind: 'window', title: DETAIL_WINDOW.title, width: DETAIL_WINDOW.width, height: DETAIL_WINDOW.height },
];

const COMPONENTS = {
    overview: OverviewWidget,
    [DETAIL_WINDOW.pluginSlug]: SystemMonitorApp,
};

const instances = new Map();

export function mountSurface(surfaceId, container, ctx) {
    const Component = COMPONENTS[surfaceId];
    if (!Component) {
        throw new Error(`Surface "${surfaceId}" is unknown to the metrics widget`);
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
