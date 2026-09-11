// Paket widget "ai-chat" — satu surface overlay (panel chat mengambang).
// Backend menyertai paket (app/Widgets/AiChat): route api/ai-chat/* + tabel
// ai_chat_sessions. ctx.apiBase ('/api/ai-chat') menjaga URL tak di-hardcode.
import { mount, unmount } from 'svelte';
import AiChat from './AiChat.svelte';

export const surfaces = [{ id: 'panel', kind: 'overlay', order: 1 }];

const COMPONENTS = { panel: AiChat };

const instances = new Map();

export function mountSurface(surfaceId, container, ctx) {
    const Component = COMPONENTS[surfaceId];
    if (!Component) {
        throw new Error(`Surface "${surfaceId}" tidak dikenal di widget ai-chat`);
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
